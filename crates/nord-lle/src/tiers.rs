//! `EngineTiers`: which execution tier ARM0 and the SHARC nodes run on. The default is today's
//! behaviour (the interpreter tiers) and every other combination must produce the same
//! `LleEngine::digest()` and host buffer, which `tier_tests` proves on synthetic images.
//!
//! | Side | Tier | What runs | Needs |
//! |---|---|---|---|
//! | ARM0 | `Baseline` | `Machine::run_tick_idle` (predecode cache, idle skipping) | nothing |
//! | ARM0 | `Superblock` | the same tick schedule with `nord_arm::machine::sb::run::run_sb_full` as slice runner (tier 2) | nothing |
//! | ARM0 | `Native` | `Superblock` plus the tier 3 backend when the host can run native code | cargo feature `sb-native` |
//! | SHARC | `Interp` | `lean_pass` (`Core::step` to the poll loop) | nothing |
//! | SHARC | `Uop` | `Core::enable_uop` + `lean_pass_uop` (tier 1) | nothing |
//! | SHARC | `Native` | `Uop` armed with `UopConfig::native` (tier 2, stub: degrades to tier 1) | cargo feature `uop-native` |
//!
//! A tier that needs a feature the build lacks is an error ([`EngineTiers::check`]), never a
//! silent fallback: a measurement of "native" that ran the interpreter would be a wrong number.

use std::fmt;
use std::str::FromStr;

/// ARM0 execution tier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArmTier {
    /// `Machine::run_tick_idle` (today's behaviour).
    #[default]
    Baseline,
    /// Trace superblocks (`machine/sb`, tier 2, safe Rust).
    Superblock,
    /// Superblocks with the native backend (feature `sb-native`).
    Native,
}

/// SHARC node execution tier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SharcTier {
    /// `Core::step` (today's behaviour).
    #[default]
    Interp,
    /// The uop engine, tier 1.
    Uop,
    /// The uop engine armed with the native config (feature `uop-native`).
    Native,
    /// The uop engine with every pass replayed on the interpreter and compared; a difference
    /// panics (`Engine::UopChecked`). Allocates: an exactness run, not a speed tier, so it is
    /// not in [`EngineTiers::all`] and the matrix never runs it.
    UopChecked,
}

/// The tiers of one engine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EngineTiers {
    pub arm: ArmTier,
    pub sharc: SharcTier,
}

impl EngineTiers {
    /// Today's behaviour: interpreter everywhere. Same as `default()`.
    pub const BASELINE: Self = Self {
        arm: ArmTier::Baseline,
        sharc: SharcTier::Interp,
    };

    /// `Ok` when this build can run every tier asked for.
    pub fn check(&self) -> Result<(), String> {
        if self.arm == ArmTier::Native && !cfg!(feature = "sb-native") {
            return Err(
                "ARM tier `sb-native` needs a build with feature nord-lle/sb-native".into(),
            );
        }
        if self.sharc == SharcTier::Native && !cfg!(feature = "uop-native") {
            return Err(
                "SHARC tier `uop-native` needs a build with feature nord-lle/uop-native".into(),
            );
        }
        Ok(())
    }

    /// Every combination of the tiers, whether this build can run it or not, the baseline first.
    pub fn all() -> Vec<Self> {
        let arms = [ArmTier::Baseline, ArmTier::Superblock, ArmTier::Native];
        let sharcs = [SharcTier::Interp, SharcTier::Uop, SharcTier::Native];
        arms.iter()
            .flat_map(|&arm| sharcs.iter().map(move |&sharc| Self { arm, sharc }))
            .collect()
    }

    /// Every combination this build can run, the baseline first.
    pub fn all_available() -> Vec<Self> {
        Self::all()
            .into_iter()
            .filter(|t| t.check().is_ok())
            .collect()
    }
}

impl ArmTier {
    /// Command-line name (`baseline`, `sb`, `sb-native`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Baseline => "baseline",
            Self::Superblock => "sb",
            Self::Native => "sb-native",
        }
    }
}

impl SharcTier {
    /// Command-line name (`interp`, `uop`, `uop-native`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Interp => "interp",
            Self::Uop => "uop",
            Self::Native => "uop-native",
            Self::UopChecked => "uop-checked",
        }
    }
}

impl FromStr for ArmTier {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "baseline" => Ok(Self::Baseline),
            "sb" => Ok(Self::Superblock),
            "sb-native" => Ok(Self::Native),
            _ => Err(format!("unknown ARM tier {s:?} (baseline, sb, sb-native)")),
        }
    }
}

impl FromStr for SharcTier {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "interp" => Ok(Self::Interp),
            "uop" => Ok(Self::Uop),
            "uop-native" => Ok(Self::Native),
            "uop-checked" => Ok(Self::UopChecked),
            _ => Err(format!(
                "unknown SHARC tier {s:?} (interp, uop, uop-native, uop-checked)"
            )),
        }
    }
}

impl fmt::Display for EngineTiers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "arm={} sharc={}", self.arm.name(), self.sharc.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_interpreter_on_both_sides() {
        assert_eq!(EngineTiers::default(), EngineTiers::BASELINE);
        assert_eq!(
            EngineTiers::default().to_string(),
            "arm=baseline sharc=interp"
        );
        assert!(EngineTiers::default().check().is_ok());
    }

    #[test]
    fn names_round_trip_and_unknown_names_are_errors() {
        for a in [ArmTier::Baseline, ArmTier::Superblock, ArmTier::Native] {
            assert_eq!(a.name().parse::<ArmTier>(), Ok(a));
        }
        for s in [SharcTier::Interp, SharcTier::Uop, SharcTier::Native] {
            assert_eq!(s.name().parse::<SharcTier>(), Ok(s));
        }
        assert!("sb2".parse::<ArmTier>().unwrap_err().contains("sb-native"));
        assert!("jit"
            .parse::<SharcTier>()
            .unwrap_err()
            .contains("uop-native"));
    }

    #[test]
    fn a_native_tier_without_its_feature_is_refused_not_degraded() {
        let arm = EngineTiers {
            arm: ArmTier::Native,
            ..EngineTiers::BASELINE
        };
        let sharc = EngineTiers {
            sharc: SharcTier::Native,
            ..EngineTiers::BASELINE
        };
        assert_eq!(arm.check().is_ok(), cfg!(feature = "sb-native"));
        assert_eq!(sharc.check().is_ok(), cfg!(feature = "uop-native"));
        if !cfg!(feature = "sb-native") {
            assert!(arm.check().unwrap_err().contains("nord-lle/sb-native"));
        }
    }

    #[test]
    fn all_available_starts_with_the_baseline_and_lists_each_combination_once() {
        let all = EngineTiers::all_available();
        assert_eq!(all[0], EngineTiers::BASELINE);
        let arms = if cfg!(feature = "sb-native") { 3 } else { 2 };
        let sharcs = if cfg!(feature = "uop-native") { 3 } else { 2 };
        assert_eq!(all.len(), arms * sharcs);
        for (i, t) in all.iter().enumerate() {
            assert!(!all[i + 1..].contains(t), "{t} twice");
        }
        // `all` is the full grid; the available ones are the subset this build can run
        let grid = EngineTiers::all();
        assert_eq!((grid.len(), grid[0]), (9, EngineTiers::BASELINE));
        assert!(all.iter().all(|t| grid.contains(t)));
    }
}
