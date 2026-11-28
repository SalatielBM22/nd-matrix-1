//! ARM0 contenders of `lle-gates`: the six-phase tick loop of `arm-lle-bench` (`arm_bench::run_all`,
//! per-tick wall time) on one booted machine, cloned for every run. `plain` and `predecode` are
//! the idle-skipping loop of `arm-lle-bench`. The superblock tiers cannot be selected on a
//! `Machine` until the seam lands, so `noskip` (`Machine::run`) and `sb` (`run_sb_full`) run the
//! same tick loop without idle skipping (`arm_sb.rs`) and form the A/B; `sb-native` is listed as
//! unavailable instead of being measured as something else.

use crate::arm_sb::{run_phases, Driver};
use crate::exact::pair_fingerprint;
use crate::sched::{Contender, RunError, Sample};
use nord_arm::machine::Machine;
use nord_tools::arm_bench::run_all;
use std::rc::Rc;

/// A tier as the command line names it and what it needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// `Cpu::step`, the oracle path (`Machine::predecode = false`), with idle skipping.
    Plain,
    /// The predecode cache (the default of `Machine::new`), with idle skipping: the loop of
    /// `arm-lle-bench`.
    Predecode,
    /// `Machine::run` without idle skipping: tier 1 of the like-for-like A/B with `Sb`.
    NoSkip,
    /// Superblock tier 2 through `run_sb_full`, without idle skipping (`arm_sb.rs`).
    Sb,
    /// Superblock tier 3, native code (`sb-native`).
    SbNative,
}

pub const TIERS: [(&str, Tier); 5] = [
    ("plain", Tier::Plain),
    ("predecode", Tier::Predecode),
    ("noskip", Tier::NoSkip),
    ("sb", Tier::Sb),
    ("sb-native", Tier::SbNative),
];

/// Why a tier cannot be measured here, `None` when it can.
pub fn unavailable(tier: Tier) -> Option<&'static str> {
    match tier {
        Tier::SbNative => Some(
            "the native backend is a skeleton (NativeBackend::compile returns None), so it would measure tier 2",
        ),
        _ => None,
    }
}

/// The run of one tier: all phases at `budget` instructions per tick, ticks in microseconds.
pub fn run_tier(base: &Machine, tier: Tier, budget: u64, scale: usize) -> Result<Sample, RunError> {
    if let Some(why) = unavailable(tier) {
        return Err(RunError::Unavailable(why.into()));
    }
    match tier {
        Tier::NoSkip => return Ok(run_phases(base, Driver::Run, budget, scale)?),
        Tier::Sb => return Ok(run_phases(base, Driver::Sb, budget, scale)?),
        _ => {}
    }
    let mut m = base.clone();
    m.predecode = tier == Tier::Predecode;
    let r = run_all(&m, budget, scale);
    Ok(Sample {
        us: r.ms.iter().map(|ms| ms * 1e3).collect(),
        // thread cycles are not microseconds on every platform: no CPU column for the ARM loop
        cpu_us: Vec::new(),
        steps: Vec::new(),
        counters: None,
        steady: true,
        fingerprint: Some(pair_fingerprint(r.state, r.digest)),
        steady_us: None,
    })
}

pub fn contender(
    base: Rc<Machine>,
    name: &str,
    tier: Tier,
    budget: u64,
    scale: usize,
) -> Contender {
    Contender {
        label: name.into(),
        timed: true,
        run: Box::new(move || run_tier(&base, tier, budget, scale)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_native_tier_says_why_it_is_not_measured() {
        for t in [Tier::Plain, Tier::Predecode, Tier::NoSkip, Tier::Sb] {
            assert!(unavailable(t).is_none(), "{t:?}");
        }
        assert!(unavailable(Tier::SbNative).unwrap().contains("skeleton"));
        let m = Machine::new();
        assert!(
            matches!(run_tier(&m, Tier::SbNative, 1000, 1), Err(RunError::Unavailable(w)) if w.contains("native"))
        );
    }

    #[test]
    fn tier_names_are_unique() {
        let mut n: Vec<&str> = TIERS.iter().map(|t| t.0).collect();
        n.sort_unstable();
        n.dedup();
        assert_eq!(n.len(), TIERS.len());
    }
}
