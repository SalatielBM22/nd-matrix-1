//! ARM0 on the superblock tiers: the tick of `Machine::run_tick_idle` with `run_sb_full` as the
//! slice runner.
//!
//! The seam that would put the tiers inside `Machine::run` (`docs/specs/arm0-superblocks.md` s6,
//! W4-SEAM) does not exist yet, so the engine owns the [`SbState`] and the idle-skipping schedule
//! is the one of `Machine::run_idle_skip`, line for line, with one change: each slice runs through
//! `run_sb_full`. That is the construction `machine/sb/run/idle_tests.rs` proves equal to the
//! interpreter; `tier_tests` proves it again through the whole engine digest.
//!
//! The probes (`probe_idle`) and the timer interrupt (`inject_irq`) run on the interpreter and pop
//! `Mem::stale_code` without telling the state (`Machine::sb` does not exist), so every trace is
//! flushed after each of them (`SbState::flush_all`): exact, at the price of rebuilding hot traces.
//! After the seam the placeholder protocol replaces the flush.
//!
//! ASSUMED: the trace hotness (`SbConfig::default().hot`, 24) of tier 2 is `NS4_SB=1`'s; it is a
//! speed knob only, exactness does not depend on it (`Arm0::sb.cfg` is public for tests).

use nord_arm::cpu::Fault;
use nord_arm::machine::boot::TIMER_IRQ;
use nord_arm::machine::idle::{IdleStats, MAX_SLICE, MIN_SLICE};
use nord_arm::machine::sb::run::run_sb_full;
use nord_arm::machine::sb::{SbConfig, SbState};
use nord_arm::machine::{Machine, Stop, LOW_MEMORY, SENTINEL};

use crate::tiers::ArmTier;

/// The configuration of a tier: tier 2 with every peephole pass and the production hotness
/// (what `NS4_SB=1` selects), plus the native flag for [`ArmTier::Native`].
pub fn sb_config(tier: ArmTier) -> SbConfig {
    let on = SbConfig {
        hot: SbConfig::default().hot,
        ..SbConfig::on()
    };
    match tier {
        ArmTier::Baseline => SbConfig::default(),
        ArmTier::Superblock => on,
        ArmTier::Native => SbConfig { native: true, ..on },
    }
}

/// A fresh state for `tier`. The second value is true when native code really is installed
/// (feature `sb-native` and a host that runs it); false means the tier runs on tier 2, which is
/// exact by construction (`docs/specs/arm0-superblocks.md` s1).
pub fn new_state(tier: ArmTier) -> (SbState, bool) {
    let sb = SbState {
        cfg: sb_config(tier),
        ..SbState::default()
    };
    with_backend(sb, tier)
}

#[cfg(feature = "sb-native")]
fn with_backend(mut sb: SbState, tier: ArmTier) -> (SbState, bool) {
    if tier == ArmTier::Native {
        if let Some(b) = nord_arm::machine::sb::native::NativeBackend::new() {
            sb.backend = Some(Box::new(b));
            return (sb, true);
        }
    }
    (sb, false)
}

#[cfg(not(feature = "sb-native"))]
fn with_backend(sb: SbState, _tier: ArmTier) -> (SbState, bool) {
    (sb, false)
}

/// `Machine::run_idle_skip` with `run_sb_full` as the slice runner.
fn idle_skip(m: &mut Machine, sb: &mut SbState, budget: u64, stats: &mut IdleStats) -> Stop {
    let end = m.cpu.insns + budget;
    let mut slice = MIN_SLICE;
    while m.cpu.insns < end {
        let remaining = end - m.cpu.insns;
        let before = m.cpu.insns;
        let (_, stop) = run_sb_full(m, sb, slice.min(remaining), SENTINEL, m.stop_pc);
        stats.executed += m.cpu.insns - before;
        match stop {
            Stop::Budget => {}
            Stop::Fault(Fault::Wfi) => {
                stats.wfi += 1;
                m.wfi += 1;
                stats.skipped += end - m.cpu.insns;
                m.cpu.insns = end;
                return Stop::Budget;
            }
            other => return other,
        }
        let remaining = end - m.cpu.insns;
        if remaining == 0 {
            break;
        }
        stats.probes += 1;
        let before = m.cpu.insns;
        let (period, stop) = m.probe_idle(remaining);
        sb.flush_all();
        stats.executed += m.cpu.insns - before;
        stats.probe_executed += m.cpu.insns - before;
        if let Some(Stop::Fault(Fault::Wfi)) = stop {
            stats.wfi += 1;
            m.wfi += 1;
            stats.skipped += end - m.cpu.insns;
            m.cpu.insns = end;
            return Stop::Budget;
        }
        if let Some(s) = stop {
            return s;
        }
        match period {
            Some(l) => {
                let k = (end - m.cpu.insns) / l;
                m.cpu.insns += k * l;
                stats.skips += 1;
                stats.skipped += k * l;
                slice = MIN_SLICE;
            }
            None => slice = (slice * 2).min(MAX_SLICE),
        }
    }
    Stop::Budget
}

/// `Machine::run_tick_idle` over [`idle_skip`]: `insns` of virtual time, then the low-memory
/// zeroing and the timer interrupt.
pub fn tick(m: &mut Machine, sb: &mut SbState, insns: u64, stats: &mut IdleStats) -> Stop {
    let stop = idle_skip(m, sb, insns, stats);
    if matches!(stop, Stop::Budget) {
        m.bus.mem.zero(0, LOW_MEMORY as usize);
        m.inject_irq(TIMER_IRQ);
        sb.flush_all();
    }
    stop
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: u32 = 0xC000_0000;

    fn machine(code: &[u32]) -> Machine {
        let mut m = Machine::new();
        for (i, w) in code.iter().enumerate() {
            m.bus.mem.write32(CODE + 4 * i as u32, *w);
        }
        m.cpu.r[15] = CODE;
        m
    }

    #[test]
    fn configurations_follow_the_tier_and_the_baseline_is_off() {
        assert!(!sb_config(ArmTier::Baseline).enabled);
        let sb = sb_config(ArmTier::Superblock);
        assert!(sb.enabled && !sb.native && sb.hot == SbConfig::default().hot && sb.fuse);
        assert!(sb_config(ArmTier::Native).native);
        let (s, native) = new_state(ArmTier::Superblock);
        assert!(s.cfg.enabled && !native && s.backend.is_none());
        let (_, native) = new_state(ArmTier::Native);
        assert!(!native || cfg!(feature = "sb-native"));
    }

    #[test]
    fn a_tier_tick_equals_the_baseline_tick_on_spin_wfi_and_counting_programs() {
        let programs: [&[u32]; 3] = [
            &[0xE351_0000, 0x01A0_2002, 0xEAFF_FFFC], // spin: cmp ; moveq ; b
            &[0xEE07_0F90, 0xE281_1001, 0xEAFF_FFFE], // wfi ; add ; b .
            &[0xE280_0001, 0xEAFF_FFFD],              // add r0,r0,#1 ; b .-4
        ];
        for code in programs {
            let (mut a, mut b) = (machine(code), machine(code));
            let (mut sa, mut sbs) = (IdleStats::default(), IdleStats::default());
            let mut sb = SbState {
                cfg: SbConfig::on(),
                ..SbState::default()
            };
            for t in 0..4 {
                let ra = a.run_tick_idle(20_000, &mut sa);
                let rb = tick(&mut b, &mut sb, 20_000, &mut sbs);
                assert_eq!((ra, sa), (rb, sbs), "tick {t} of {code:x?}");
                assert_eq!(
                    (a.wfi, a.cpu.insns, a.cpu.r, a.state_hash()),
                    (b.wfi, b.cpu.insns, b.cpu.r, b.state_hash()),
                    "tick {t} of {code:x?}"
                );
            }
        }
    }
}
