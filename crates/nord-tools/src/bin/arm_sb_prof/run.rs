//! Boot, prelude and the measured window of `arm-sb-prof`.
//!
//! The window runs whole ticks of `tick_insns` virtual instructions flat out (no idle skipping,
//! so every instruction of the budget really executes), each followed by the 24 kHz-style tick
//! tail of `Machine::run_tick_idle`: low memory zeroed, the timer interrupt injected (a nested
//! tier-1 `call_preserving`), the messages drained. Tier `t1` runs the budget through
//! `Machine::run`, tier `sb` through `run_sb_full`; both leave the same state (`--check`).

use super::args::Tier;
use nord_arm::machine::boot::TIMER_IRQ;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::metrics::digest_messages;
use nord_arm::machine::sb::{run::run_sb_full, SbConfig, SbState};
use nord_arm::machine::uart::note_on;
use nord_arm::machine::{Machine, Stop};

/// ASSUMED: virtual instruction cap of the boot, as `arm-sb-bench`.
const BOOT_MAX: u64 = 1_500_000_000;
/// ASSUMED: arena pages reserved after the boot (no effect on the counters).
const RESERVE_PAGES: usize = 16_384;
/// ASSUMED: the eight keys of `arm-lle-bench` (a C major scale from middle C).
const KEYS8: [u8; 8] = [60, 62, 64, 65, 67, 69, 71, 72];
/// ASSUMED: ticks of each phase before the key phase, as the plan of `arm-lle-bench`
/// (load, idle, key1 on, key1 off), scaled by `prelude_scale` percent.
const PRELUDE: [u64; 4] = [800, 300, 200, 200];

/// Everything observable after a window, for the equality check between tiers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Observed {
    pub state: u64,
    pub messages: u64,
    pub insns: u64,
}

/// Boot the user's OS image like `arm-sb-bench` and return the machine at the main loop.
pub fn boot(code: &[u8], sram: &[u8], eeprom: &[u8]) -> Result<Machine, String> {
    let mut m = Machine::new();
    m.prepare_system(code, sram)
        .map_err(|s| format!("prepare_system stopped with {s:?}"))?;
    m.bus
        .i2c
        .as_mut()
        .ok_or("the board has no I2C EEPROM")?
        .load_image(eeprom);
    let mut stats = IdleStats::default();
    let (_, _, stop) = m.boot_system(BOOT_MAX, &mut stats);
    if stop != Stop::StopPc {
        return Err(format!(
            "the boot ended with {stop:?} at pc {:#x}",
            m.cpu.pc()
        ));
    }
    m.install_dsp_ports();
    m.install_dsp_return();
    m.enable_real_timer();
    m.bus.mem.reserve_pages(RESERVE_PAGES);
    Ok(m)
}

/// Phases before the window on the idle-skipping tier-1 path, so the window starts in the loaded
/// steady state; then the first MIDI chord of the key phase is sent.
pub fn prelude(m: &mut Machine, scale: u64, tick_insns: u64) -> Result<(), String> {
    let mut stats = IdleStats::default();
    let mut scratch = Vec::with_capacity(4096);
    for (i, ticks) in PRELUDE.iter().enumerate() {
        for _ in 0..(ticks * scale / 100).max(1) {
            let stop = m.run_tick_idle(tick_insns, &mut stats);
            scratch.clear();
            m.drain_messages_into(&mut scratch);
            if !matches!(stop, Stop::Budget) {
                return Err(format!(
                    "prelude phase {i}: {stop:?} at pc {:#x}",
                    m.cpu.pc()
                ));
            }
        }
    }
    KEYS8.iter().for_each(|k| m.send_midi(&note_on(*k, 100, 0)));
    Ok(())
}

/// The superblock state the tool runs with: tier 2 and every pass, `hot` dispatches before a build.
pub fn sb_state(hot: u16) -> SbState {
    SbState {
        cfg: SbConfig {
            hot,
            ..SbConfig::on()
        },
        ..SbState::default()
    }
}

/// `ticks` ticks of `budget` instructions in `tier`. Messages are digested into `digest`.
#[inline(never)]
pub fn run_ticks(
    m: &mut Machine,
    sb: &mut SbState,
    tier: Tier,
    ticks: u64,
    budget: u64,
    digest: &mut Vec<nord_arm::machine::system::Message>,
) -> Result<(), String> {
    for i in 0..ticks {
        let stop = match tier {
            Tier::T1 => m.run(budget, 0, None).1,
            Tier::Sb => run_sb_full(m, sb, budget, 0, None).1,
        };
        if !matches!(stop, Stop::Budget) {
            return Err(format!("tick {i}: {stop:?} at pc {:#x}", m.cpu.pc()));
        }
        m.zero_low_memory();
        m.inject_irq(TIMER_IRQ);
        m.drain_messages_into(digest);
    }
    Ok(())
}

/// The counted window: this function is the `--toggle-collect` target of `callgrind`, so the
/// host instruction count covers exactly these ticks.
#[inline(never)]
pub fn measured_window(
    m: &mut Machine,
    sb: &mut SbState,
    tier: Tier,
    ticks: u64,
    budget: u64,
    digest: &mut Vec<nord_arm::machine::system::Message>,
) -> Result<(), String> {
    run_ticks(m, sb, tier, ticks, budget, digest)
}

/// Switch callgrind instrumentation on or off from inside the run (`ARM_SB_PROF_CG=1`, started
/// with `valgrind --tool=callgrind --instr-atstart=no`): the boot then runs at near-native speed
/// and only the window is counted. A no-op when the variable is unset.
pub fn callgrind(on: bool) {
    if std::env::var_os("ARM_SB_PROF_CG").is_none() {
        return;
    }
    let _ = std::process::Command::new("callgrind_control")
        .args(["-i", if on { "on" } else { "off" }])
        .arg(std::process::id().to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Warm up, run the window and observe the machine.
pub fn window(
    m: &mut Machine,
    sb: &mut SbState,
    tier: Tier,
    warm: u64,
    ticks: u64,
    budget: u64,
) -> Result<Observed, String> {
    let mut msgs = Vec::new();
    run_ticks(m, sb, tier, warm, budget, &mut msgs)?;
    let insns0 = m.cpu.insns;
    nord_arm::machine::sb::exec::prof::take();
    sb.stats = Default::default();
    callgrind(true);
    let ran = measured_window(m, sb, tier, ticks, budget, &mut msgs);
    callgrind(false);
    ran?;
    Ok(Observed {
        state: m.state_hash(),
        messages: digest_messages(&msgs),
        insns: m.cpu.insns - insns0,
    })
}

/// A deterministic synthetic machine with no firmware: a hot loop with loads, stores, compares,
/// a call and a return, a timer handler, so the tool and its tests run anywhere.
pub fn synthetic() -> Machine {
    let mut m = Machine::new();
    let code: [u32; 14] = [
        0xE3A0_1A02, // mov r1,#0x2000
        0xE3A0_0000, // mov r0,#0
        0xE591_2000, // loop: ldr r2,[r1]
        0xE282_2001, // add r2,r2,#1
        0xE581_2000, // str r2,[r1]
        0xE280_0001, // add r0,r0,#1
        0xEB00_0003, // bl +3 (fn at +0x20)
        0xE350_0064, // cmp r0,#100
        0x13A0_3001, // movne r3,#1
        0xEAFF_FFF8, // b loop
        0xE1A0_0000, // nop
        0xE1A0_0000, // nop
        0xE280_4001, // fn: add r4,r4,#1
        0xE12F_FF1E, // bx lr
    ];
    for (i, w) in code.iter().enumerate() {
        m.write32(0xC000_0000 + 4 * i as u32, *w);
    }
    m.write32(0xC000_0100, 0xE284_5001); // handler: add r5,r5,#1
    m.write32(0xC000_0104, 0xE12F_FF1E); // bx lr
    m.write32(m.layout.irq_table + 4 * TIMER_IRQ, 0xC000_0100);
    m.cpu.r[13] = 0x7000_8000;
    m.cpu.r[15] = 0xC000_0000;
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_synthetic_window_is_the_same_on_both_tiers_and_enters_traces() {
        let mut seen = Vec::new();
        for tier in [Tier::T1, Tier::Sb] {
            let mut m = synthetic();
            let mut sb = sb_state(0);
            seen.push((window(&mut m, &mut sb, tier, 1, 3, 5_000).unwrap(), sb));
        }
        assert_eq!(seen[0].0, seen[1].0);
        assert!(seen[1].1.stats.enters > 0, "the hot loop ran as a trace");
        assert_eq!(seen[0].1.stats.enters, 0, "tier 1 never enters one");
        assert_eq!(seen[1].0.insns, 3 * (5_000 + 2));
    }

    #[test]
    fn the_callgrind_switch_is_a_no_op_without_the_variable() {
        assert!(std::env::var_os("ARM_SB_PROF_CG").is_none());
        callgrind(true);
        callgrind(false);
    }

    #[test]
    fn a_window_that_ends_off_budget_is_an_error() {
        // `b .` hits the `until` of nothing, but a hook-free fault: an undefined word
        let mut m = Machine::new();
        m.write32(0xC000_0000, 0xE7F0_00F0);
        m.cpu.r[15] = 0xC000_0000;
        let mut sb = sb_state(0);
        assert!(window(&mut m, &mut sb, Tier::Sb, 0, 1, 100).is_err());
    }
}
