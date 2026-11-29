//! A02: ARM-to-DSP message stream of a fixed MIDI script, `instant` against `paced` input
//! (`nord_lle::keybed::InputMode`, `docs/research/keybed-link.md` s4). Counters only, no clock.
//!
//! ```text
//! cargo run --release -p nord-tools --bin arm-keybed-link -- <bank0_CODE.bin|OS update> <bank0_SRAM.bin|-> <eeprom_256k.bin>
//! ```

use nord_lle::arm::{Arm0, ArmHost};
use nord_lle::keybed::InputMode;
use nord_tools::keybed_link::{compare, run_plan, script, Plan, Trace, SETTLE_TICKS, TOTAL_TICKS};

fn one(
    code: &[u8],
    sram: &[u8],
    eeprom: &[u8],
    mode: InputMode,
    plan: &Plan,
) -> (Trace, u64, u64, u64) {
    let arm = Arm0::boot(code, sram, Some(eeprom)).unwrap_or_else(|e| panic!("{e}"));
    // the driver set-up reads RBR once to clear it (`0xC006788C`): count from after the boot
    let reads0 = arm.machine.bus.uart2.as_ref().map_or(0, |u| u.reads);
    let (trace, h) = run_plan(arm, mode, plan).unwrap_or_else(|e| panic!("{e}"));
    let reads = h.inner.machine.bus.uart2.as_ref().map_or(0, |u| u.reads) - reads0;
    (trace, reads, h.inner.insns(), h.inner.state_hash())
}

/// Tick windows of the report: they tile `0..TOTAL_TICKS` without a gap.
fn windows() -> [(u64, u64, &'static str); 5] {
    [
        (0, SETTLE_TICKS, "load"),
        (SETTLE_TICKS, SETTLE_TICKS + 200, "note on"),
        (SETTLE_TICKS + 200, SETTLE_TICKS + 400, "note off"),
        (SETTLE_TICKS + 400, SETTLE_TICKS + 700, "pedals, cc11"),
        (SETTLE_TICKS + 700, TOTAL_TICKS, "aftertouch, second note"),
    ]
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (code, sram, eeprom) = nord_tools::arm_bench::arm_inputs_from_args(&a);
    println!("script ({TOTAL_TICKS} ticks, first input at tick {SETTLE_TICKS}):");
    for (t, label, bytes) in script() {
        println!("  tick {t:>5}  {label:<26} {bytes:02X?}");
    }
    let bytes: usize = script().iter().map(|s| s.2.len()).sum();
    let runs: Vec<_> = [InputMode::Instant, InputMode::Paced]
        .into_iter()
        .map(|m| (m, one(&code, &sram, &eeprom, m, &script())))
        .collect();
    for (m, (t, reads, insns, state)) in &runs {
        let keyed = t.count_in(SETTLE_TICKS, TOTAL_TICKS);
        println!(
            "{:<8} messages {:>6} (from the first input on {keyed:>5}), stream digest {:#018x}, UART2 RBR reads {reads} of {bytes} bytes, insns {insns}, state {state:#018x}",
            m.name(),
            t.events.len(),
            t.digest()
        );
    }
    let (base, _, _, _) = one(&code, &sram, &eeprom, InputMode::Instant, &Vec::new());
    println!(
        "no input: messages {}, stream digest {:#018x}",
        base.events.len(),
        base.digest()
    );
    for (m, (t, ..)) in &runs {
        let d = compare(&base, t);
        println!(
            "no input vs {}: counts {:?}, same words and order: {}, first difference {:?}",
            m.name(),
            d.count,
            d.same_words,
            d.first_difference
        );
    }
    for (name, t) in [
        ("no input", &base),
        ("instant", &runs[0].1 .0),
        ("paced", &runs[1].1 .0),
    ] {
        println!("messages from tick {SETTLE_TICKS} on, {name} (tick path comm word1 word2):");
        for (tick, m) in t.events.iter().filter(|e| e.0 >= SETTLE_TICKS) {
            println!(
                "  {tick:>5} {} {} {:#010x} {:#010x}",
                m.path, m.comm, m.word1, m.word2
            );
        }
    }
    let d = compare(&runs[0].1 .0, &runs[1].1 .0);
    println!("instant vs paced: counts {:?}, same words and order: {}, first difference {:?}, tick shift {:?}", d.count, d.same_words, d.first_difference, d.shift);
    for (from, to, label) in windows() {
        println!(
            "  window {label:<24} instant {:>5}  paced {:>5}",
            runs[0].1 .0.count_in(from, to),
            runs[1].1 .0.count_in(from, to)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_windows_tile_the_run() {
        let w = windows();
        assert_eq!(w[0].0, 0);
        assert_eq!(w[4].1, TOTAL_TICKS);
        assert!(w.windows(2).all(|p| p[0].1 == p[1].0));
        // the first scripted input falls at the start of the "note on" window
        assert_eq!(script()[0].0, w[1].0);
    }
}
