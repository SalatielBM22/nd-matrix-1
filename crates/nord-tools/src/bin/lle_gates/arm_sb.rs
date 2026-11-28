//! The ARM0 tick loop without idle skipping, on two drivers: `Machine::run` (tier 1, predecode)
//! and `machine::sb::run::run_sb_full` (the superblock tiers). Same phases, same MIDI actions,
//! same end-of-tick work as `Machine::run_tick_idle` (low memory cleared, timer IRQ injected,
//! messages drained); the only difference is the driver, so the two rows are a like-for-like A/B.
//! Idle skipping is left out because `run_sb_full` has no idle skipping until the seam lands
//! (`Machine` has no `sb` field), so a comparison against the idle-skipping loop would not be
//! between tiers. Every tick therefore executes its whole budget. The `SbState` of a run starts
//! cold and lives across its ticks (traces are built during the run).

use crate::exact::pair_fingerprint;
use crate::sched::Sample;
use nord_arm::machine::boot::TIMER_IRQ;
use nord_arm::machine::metrics::digest_messages;
use nord_arm::machine::sb::run::run_sb_full;
use nord_arm::machine::sb::{SbConfig, SbState};
use nord_arm::machine::system::Message;
use nord_arm::machine::{Machine, Stop, LOW_MEMORY, SENTINEL};
use nord_tools::arm_bench::plan;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Driver {
    /// `Machine::run` (the predecode loop).
    Run,
    /// `run_sb_full` with `SbConfig::on()` (tier 2: every optimisation, `hot = 0`).
    Sb,
}

/// One tick: `budget` instructions on the driver, then the end-of-tick work of `run_tick_idle`.
fn tick(m: &mut Machine, sb: &mut SbState, d: Driver, budget: u64) -> Stop {
    let stop_pc = m.stop_pc;
    let stop = match d {
        Driver::Run => m.run(budget, SENTINEL, stop_pc).1,
        Driver::Sb => run_sb_full(m, sb, budget, SENTINEL, stop_pc).1,
    };
    if matches!(stop, Stop::Budget) {
        m.bus.mem.zero(0, LOW_MEMORY as usize);
        m.inject_irq(TIMER_IRQ);
    }
    stop
}

/// All phases once on a clone of `base`; microseconds per tick, a fingerprint of the end state and
/// message stream, and (for `sb`) the ticks in which no trace was built, which are the tier's steady
/// state: the traces of a cold `SbState` are built inside the first ticks, so the first phase would
/// otherwise measure translation, not execution.
pub fn run_phases(base: &Machine, d: Driver, budget: u64, scale: usize) -> Result<Sample, String> {
    let mut m = base.clone();
    let mut sb = SbState {
        cfg: if d == Driver::Sb {
            SbConfig::on()
        } else {
            SbConfig::default()
        },
        ..SbState::default()
    };
    let (mut us, mut steady_us) = (Vec::new(), Vec::new());
    let (mut buf, mut all): (Vec<Message>, Vec<Message>) = (Vec::with_capacity(4096), Vec::new());
    for (name, ticks, action) in plan(scale) {
        for i in 0..ticks {
            buf.clear();
            let built = sb.stats.built;
            let t = Instant::now();
            if i == 0 {
                action(&mut m);
            }
            let stop = tick(&mut m, &mut sb, d, budget);
            m.drain_messages_into(&mut buf);
            let took = t.elapsed().as_secs_f64() * 1e6;
            if !matches!(stop, Stop::Budget) {
                return Err(format!(
                    "phase {name}, tick {i}: stopped on {stop:?}, not the budget"
                ));
            }
            us.push(took);
            if sb.stats.built == built {
                steady_us.push(took);
            }
            all.extend_from_slice(&buf);
        }
    }
    Ok(Sample {
        us,
        cpu_us: Vec::new(),
        steps: Vec::new(),
        counters: None,
        steady: true,
        fingerprint: Some(pair_fingerprint(m.state_hash(), digest_messages(&all))),
        steady_us: (d == Driver::Sb).then_some(steady_us),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A machine that spins in place: `b .` at the reset code address.
    fn spinner() -> Machine {
        let mut m = Machine::new();
        m.bus.mem.write32(0xC000_0000, 0xEAFF_FFFE);
        m.cpu.r[15] = 0xC000_0000;
        m
    }

    #[test]
    fn both_drivers_run_a_tick_to_its_budget_and_leave_the_same_machine_state() {
        let (mut a, mut b) = (spinner(), spinner());
        let (mut sa, mut sb) = (SbState::default(), SbState::default());
        sb.cfg = SbConfig::on();
        assert!(matches!(
            tick(&mut a, &mut sa, Driver::Run, 5_000),
            Stop::Budget
        ));
        assert!(matches!(
            tick(&mut b, &mut sb, Driver::Sb, 5_000),
            Stop::Budget
        ));
        assert_eq!(a.cpu.insns, b.cpu.insns, "the same instructions retired");
        assert_eq!(a.state_hash(), b.state_hash(), "and the same state");
    }

    #[test]
    fn a_phase_run_makes_one_sample_per_tick_of_the_plan() {
        let m = spinner();
        let ticks: usize = plan(1).iter().map(|p| p.1).sum();
        let s = run_phases(&m, Driver::Run, 2_000, 1).unwrap();
        assert_eq!(s.us.len(), ticks);
        assert!(
            s.us.iter().all(|t| t.is_finite()),
            "a time per tick, whatever its value"
        );
        assert!(
            s.steady_us.is_none(),
            "only the trace tier has a build-free subset"
        );
    }

    #[test]
    fn the_two_drivers_end_in_the_same_state_and_the_sb_run_has_a_steady_subset() {
        let m = spinner();
        let a = run_phases(&m, Driver::Run, 3_000, 1).unwrap();
        let b = run_phases(&m, Driver::Sb, 3_000, 1).unwrap();
        assert_eq!(a.fingerprint, b.fingerprint, "state and messages agree");
        assert!(a.fingerprint.is_some());
        let steady = b.steady_us.unwrap();
        assert!(!steady.is_empty() && steady.len() <= b.us.len());
        assert!(
            steady.len() < b.us.len(),
            "the first tick builds a trace and is left out"
        );
    }
}
