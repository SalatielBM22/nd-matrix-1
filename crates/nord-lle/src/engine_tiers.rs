//! `LleEngine` and the tiers: construction with tier-capable chips, switching between ticks, and
//! the timing report. Split from `engine.rs` (code-structure: files of about 400 lines).

use crate::arm::ArmHost;
use crate::engine::{LleEngine, Precision};
use crate::node::NodeHandle;
use crate::telemetry::{LleTierTelemetry, Series, TierReport};
use crate::tier_chips::TieredChips;
use crate::tiers::{EngineTiers, SharcTier};
use nord_sharc::runner::audio_bus::Route;

impl<A: ArmHost> LleEngine<A> {
    /// [`LleEngine::new`] over tier-capable chips, running `tiers` from the first tick.
    pub fn new_tiered(
        arm: A,
        chips: TieredChips,
        routes: Vec<Route>,
        precision: Precision,
        tiers: EngineTiers,
    ) -> Result<Self, String> {
        let mut e = Self::new(arm, chips.chips, routes, precision)?;
        e.attach_handles(chips.handles)?;
        e.set_tiers(tiers)?;
        Ok(e)
    }

    /// Gives the engine the handles of its chips, one per chip in bus order (`new_tiered` does
    /// it; a hand-built engine calls it after `new`).
    pub fn attach_handles(&mut self, handles: Vec<NodeHandle>) -> Result<(), String> {
        if handles.len() != self.node_names().len() {
            return Err(format!(
                "{} tier handles for {} chips",
                handles.len(),
                self.node_names().len()
            ));
        }
        self.handles = handles;
        Ok(())
    }

    /// The tiers last set (the baseline until [`LleEngine::set_tiers`]).
    pub fn tiers(&self) -> EngineTiers {
        self.tiers
    }

    /// Switches the tiers between ticks. ARM0 changes at once, each SHARC node at its next pass
    /// (a pass boundary the virtual clock fixes). Nothing changes when the request is refused: a
    /// tier this build lacks (`EngineTiers::check`), a SHARC tier on chips that are not
    /// tier-capable, or a host without tiers.
    pub fn set_tiers(&mut self, t: EngineTiers) -> Result<(), String> {
        t.check()?;
        if t.sharc != SharcTier::Interp && self.handles.is_empty() && !self.node_names().is_empty()
        {
            return Err(format!(
                "SHARC tier {} needs tier-capable chips (`tier_chips::build_tiered_chips`)",
                t.sharc.name()
            ));
        }
        self.arm.set_tier(t.arm)?;
        for h in &self.handles {
            h.request(t.sharc);
        }
        self.tiers = t;
        Ok(())
    }

    /// Forgets the timing samples (the warm-up) and keeps every counter and the state.
    pub fn reset_timing(&mut self) {
        self.arm_series = Series::default();
        for h in &self.handles {
            h.reset_timing();
        }
    }
}

impl<A: ArmHost> LleTierTelemetry for LleEngine<A> {
    fn tier_report(&self) -> TierReport {
        TierReport {
            tiers: self.tiers,
            arm_tick: self.arm_series.summary(),
            arm: self.arm.tier_stats(),
            nodes: self
                .handles
                .iter()
                .zip(self.node_names())
                .map(|(h, n)| h.report(n))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm::FakeArm;
    use crate::tiers::ArmTier;

    #[test]
    fn handles_must_match_the_chips_and_a_sharc_tier_needs_them() {
        let mut e = LleEngine::new(FakeArm::default(), vec![], vec![], Precision::Exact).unwrap();
        assert!(e.attach_handles(vec![NodeHandle::default()]).is_err());
        // no chips at all: a SHARC tier has nothing to apply to and is accepted
        let t = EngineTiers {
            arm: ArmTier::Superblock,
            sharc: SharcTier::Uop,
        };
        e.set_tiers(t).unwrap();
        assert_eq!((e.tiers(), e.arm.tier), (t, ArmTier::Superblock));
        let r = e.tier_report();
        assert_eq!((r.tiers, r.nodes.len(), r.arm_tick.n), (t, 0, 0));
        e.run_ticks(3).unwrap();
        assert_eq!(e.tier_report().arm_tick.n, 3);
        e.reset_timing();
        assert_eq!(e.tier_report().arm_tick.n, 0);
        assert_eq!(e.stats.ticks, 3, "the state and counters stay");
    }

    #[test]
    fn a_refused_request_changes_nothing() {
        let mut e = LleEngine::new(FakeArm::default(), vec![], vec![], Precision::Exact).unwrap();
        if !cfg!(feature = "sb-native") {
            let t = EngineTiers {
                arm: ArmTier::Native,
                ..EngineTiers::BASELINE
            };
            assert!(e.set_tiers(t).is_err());
            assert_eq!(
                (e.tiers(), e.arm.tier),
                (EngineTiers::BASELINE, ArmTier::Baseline)
            );
        }
    }
}
