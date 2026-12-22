//! Poll-breaker census (`ns4-lla3`, audit row A03): boot the user's OS ARM image with the full
//! board, run the benchmark phases (`nord_tools::arm_bench::plan`) and print, per phase, every
//! device-window word read by one pc: reads, forced reads and the values memory held. Counts and
//! addresses only (D20, D128); never wall time.
//!
//!     cargo run --release -p nord-tools --bin arm-poll-census -- \
//!         <bank0_CODE.bin | OS update> <bank0_SRAM.bin | -> <eeprom_image_256k.bin>
//!
//! `NS4_POLL_BREAKER=legacy` runs the old global heuristic (the one flag, read by
//! `Machine::prepare_system`); `NS4_ALLOW=0x01c10834,...` replaces the allow-list by exactly
//! those words in every phase (leave-one-out experiments); `DUMP=file` writes every message.
//! `PHASE_SCALE` (percent of the tick counts, default 100) and `TICK_INSNS` (default 200000).

use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::poll::{AllowEntry, SiteCensus, When};
use nord_arm::machine::{Machine, Stop};
use nord_tools::arm_bench::{arm_inputs_from_args, plan, RESERVE_PAGES};
use std::collections::BTreeMap;

type Sites = BTreeMap<(u32, u32), SiteCensus>;

fn env_num(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn delta(now: &Sites, before: &Sites) -> Sites {
    let mut out = Sites::new();
    for (k, s) in now {
        let b = before.get(k);
        let (r0, f0, o0) = b.map_or((0, 0, 0), |b| (b.reads, b.fires, b.owned));
        if s.reads > r0 {
            let mut d = s.clone();
            d.reads -= r0;
            d.fires -= f0;
            d.owned -= o0;
            out.insert(*k, d);
        }
    }
    out
}

fn print_phase(name: &str, ticks: usize, d: &Sites, msgs: &[nord_arm::machine::system::Message]) {
    let reads: u64 = d.values().map(|s| s.reads).sum();
    let fires: u64 = d.values().map(|s| s.fires - s.owned.min(s.fires)).sum();
    println!(
        "phase {name}: {ticks} ticks, {} messages (digest {:016x}), {reads} device reads, {fires} forced and kept",
        msgs.len(),
        nord_arm::machine::metrics::digest_messages(msgs)
    );
    for ((word, pc), s) in d {
        println!(
            "  {word:#010x} pc {pc:#010x} reads {:>9} fires {:>9} owned {:>9} first {:#010x} last {:#010x} distinct {}",
            s.reads, s.fires, s.owned, s.first, s.last, s.distinct
        );
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (code, sram, eeprom) = arm_inputs_from_args(&a);
    let scale = env_num("PHASE_SCALE", 100) as usize;
    let tick = env_num("TICK_INSNS", 200_000);
    let mut m = Machine::new();
    // `NS4_ALLOW=0x1c10834,0x1c14184` allows exactly those words in every phase
    if let Ok(v) = std::env::var("NS4_ALLOW") {
        let words = v
            .split(',')
            .filter_map(|w| u32::from_str_radix(w.trim().trim_start_matches("0x"), 16).ok());
        m.bus.poll.set_allow(
            words
                .map(|lo| AllowEntry {
                    lo,
                    hi: lo + 4,
                    when: When::Always,
                    reason: "experiment",
                })
                .collect(),
        );
    }
    m.bus.poll.enable_census();
    m.prepare_system(&code, &sram)
        .unwrap_or_else(|e| panic!("{}", m.stop_reason(e)));
    m.bus.i2c.as_mut().expect("i2c").load_image(&eeprom);
    let mut idle = IdleStats::default();
    let (n, _, stop) = m.boot_system(1_500_000_000, &mut idle);
    println!("boot: {stop:?} pc={:#x} {n} virtual insns", m.cpu.pc());
    let (boot_hits, boot_waits) = (m.bus.poll_hits, m.bus.poll.unlisted_waits);
    let mut seen = m.bus.poll.census.clone().unwrap_or_default();
    print_phase("boot", 0, &seen, &[]);
    m.install_dsp_ports();
    m.install_dsp_return();
    m.enable_real_timer();
    m.bus.mem.reserve_pages(RESERVE_PAGES);
    let mut all = Vec::new();
    // `DUMP=file` writes every message (phase, path, comm, words, pc) for a diff of two runs
    let mut dump = std::env::var_os("DUMP").map(|_| String::new());
    for (name, ticks, action) in plan(scale) {
        let mut msgs = Vec::new();
        for i in 0..ticks {
            if i == 0 {
                action(&mut m);
            }
            let s = m.run_tick_idle(tick, &mut idle);
            assert!(matches!(s, Stop::Budget), "{name} tick {i}: {s:?}");
            m.drain_messages_into(&mut msgs);
        }
        let now = m.bus.poll.census.clone().unwrap_or_default();
        print_phase(name, ticks, &delta(&now, &seen), &msgs);
        seen = now;
        if let Some(d) = dump.as_mut() {
            for g in &msgs {
                d.push_str(&format!(
                    "{name}	{}	{}	{:08x}	{:08x}	{:08x}
",
                    g.path, g.comm, g.word1, g.word2, g.pc
                ));
            }
        }
        all.extend(msgs);
    }
    if let (Some(d), Some(p)) = (dump, std::env::var_os("DUMP")) {
        std::fs::write(p, d).expect("write DUMP");
    }
    println!(
        "listed fires {:?} unlisted waits {}",
        m.bus.poll.entry_fires, m.bus.poll.unlisted_waits
    );
    // the proof of audit row A03: after the boot no read is forced, in any phase
    let after = m.bus.poll_hits - boot_hits;
    println!(
        "after boot: forced reads {after}, would-be fires left alone {}",
        m.bus.poll.unlisted_waits - boot_waits
    );
    for r in m.stub_report() {
        println!(
            "stub {:<18} {:#010x} hits {:>9} {}",
            r.name,
            r.addr,
            r.hits,
            r.hook.map_or("not installed".into(), |h| format!("{h:?}"))
        );
    }
    println!("null calls {}", m.null_call_count);
    println!(
        "digest {:016x} messages {} forced {} sites>limit {}",
        nord_arm::machine::metrics::digest_messages(&all),
        all.len(),
        m.bus.poll_hits,
        m.bus.poll_sites()
    );
    if after != 0 && m.bus.poll.mode == nord_arm::machine::poll::PollMode::PerAddress {
        eprintln!("FAIL: {after} reads forced after the boot");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(reads: u64, fires: u64, owned: u64) -> SiteCensus {
        let mut s = SiteCensus::default();
        (s.reads, s.fires, s.owned) = (reads, fires, owned);
        s
    }

    #[test]
    fn delta_keeps_only_the_sites_read_since_the_last_phase() {
        let before = Sites::from([((8, 4), site(50, 10, 2)), ((12, 4), site(3, 0, 0))]);
        let now = Sites::from([
            ((8, 4), site(80, 25, 2)),
            ((12, 4), site(3, 0, 0)),
            ((16, 4), site(5, 0, 5)),
        ]);
        let d = delta(&now, &before);
        assert_eq!(d.len(), 2);
        assert_eq!(
            (d[&(8, 4)].reads, d[&(8, 4)].fires, d[&(8, 4)].owned),
            (30, 15, 0)
        );
        assert_eq!(d[&(16, 4)].owned, 5);
    }

    #[test]
    fn env_num_falls_back_to_the_default() {
        assert_eq!(env_num("NS4_NO_SUCH_VARIABLE_FOR_TEST", 7), 7);
    }
}
