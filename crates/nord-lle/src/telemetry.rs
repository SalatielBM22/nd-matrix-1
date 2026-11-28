//! Timing and counters of the tiers, for the gate tool: per-tick ARM time, per-pass SHARC time
//! (p50, p99, max) and the uop step split (`steps_uop` against `steps_core_step`).
//!
//! `LleTelemetry::fill_telemetry` fills `TelemetrySnapshot`, the fixed-size seqlock payload of the
//! panel (OLED words, LEDs, frame, ARM ms) in `nord-core`; it has no room for per-pass series and
//! that file is not this crate's. [`LleTierTelemetry`] is the engine-side twin: same engine, a
//! richer report. Wall times are measurements: they are never part of `LleEngine::digest()`.

use crate::arm::ArmTierStats;
use crate::tiers::{EngineTiers, SharcTier};
use nord_sharc::core::UopStats;

/// Samples kept per series; beyond it the count, total and max still grow but the percentiles
/// describe the first `SERIES_CAP` samples (`Summary::truncated`). 4 M samples = 16 MB.
pub const SERIES_CAP: usize = 1 << 22;

/// Nanosecond samples of one repeated event (an ARM tick, a SHARC pass).
#[derive(Clone, Debug, Default)]
pub struct Series {
    samples: Vec<u32>,
    count: u64,
    total: u64,
    max: u64,
}

/// Distribution of a [`Series`], nanoseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Events seen.
    pub n: u64,
    pub p50: u64,
    pub p99: u64,
    pub max: u64,
    /// Sum over all events.
    pub total: u64,
    /// More events than [`SERIES_CAP`]: p50 and p99 cover the first `SERIES_CAP` only.
    pub truncated: bool,
}

impl Series {
    /// Records one event of `ns` nanoseconds.
    pub fn record(&mut self, ns: u64) {
        self.count += 1;
        self.total += ns;
        self.max = self.max.max(ns);
        if self.samples.len() < SERIES_CAP {
            self.samples.push(u32::try_from(ns).unwrap_or(u32::MAX));
        }
    }

    /// p50, p99 and max (nearest rank on the sorted samples, as `pass_sched::summarize`).
    pub fn summary(&self) -> Summary {
        let mut s = self.samples.clone();
        s.sort_unstable();
        let at = |q: f64| {
            s.get(((s.len().max(1) - 1) as f64 * q).round() as usize)
                .map_or(0, |v| u64::from(*v))
        };
        Summary {
            n: self.count,
            p50: at(0.5),
            p99: at(0.99),
            max: self.max,
            total: self.total,
            truncated: self.count > self.samples.len() as u64,
        }
    }
}

/// The step counters of the uop engine of one core, summed over the periods it was armed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StepSplit {
    pub passes: u64,
    /// Steps accounted by uops (of any kind).
    pub steps_uop: u64,
    /// Of those, run by `Interp` uops.
    pub steps_interp_uop: u64,
    /// Steps the pass loop ran through `Core::step` because no block ran.
    pub steps_core_step: u64,
    pub steps_native: u64,
    pub translations: u64,
    pub smc: u64,
    pub maintain_calls: u64,
}

impl StepSplit {
    /// The split of one core's counters.
    pub fn of(s: &UopStats) -> Self {
        Self {
            passes: s.passes,
            steps_uop: s.steps_uop,
            steps_interp_uop: s.steps_interp_uop,
            steps_core_step: s.steps_core_step,
            steps_native: s.steps_native,
            translations: s.translations,
            smc: s.smc,
            maintain_calls: s.maintain_calls,
        }
    }

    /// Field-wise sum.
    pub fn plus(&self, o: &Self) -> Self {
        Self {
            passes: self.passes + o.passes,
            steps_uop: self.steps_uop + o.steps_uop,
            steps_interp_uop: self.steps_interp_uop + o.steps_interp_uop,
            steps_core_step: self.steps_core_step + o.steps_core_step,
            steps_native: self.steps_native + o.steps_native,
            translations: self.translations + o.translations,
            smc: self.smc + o.smc,
            maintain_calls: self.maintain_calls + o.maintain_calls,
        }
    }
}

/// One DSP node in a [`TierReport`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NodeTierReport {
    pub name: String,
    /// The tier asked for.
    pub requested: SharcTier,
    /// The tier the node really runs: SY and SMP are `Interp` whatever was asked (their pass is
    /// `SyModel::pass`, which has no uop path).
    pub effective: SharcTier,
    /// Per-pass wall time (message delivery, input write, pass, output read).
    pub pass: Summary,
    /// Uop counters, zero while the node never ran armed.
    pub uop: StepSplit,
}

/// Everything the gate tool reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TierReport {
    pub tiers: EngineTiers,
    /// Wall time of `ArmHost::tick` plus the message drain, per engine step.
    pub arm_tick: Summary,
    /// Counters of the ARM tier, `None` for a host without tiers.
    pub arm: Option<ArmTierStats>,
    pub nodes: Vec<NodeTierReport>,
}

impl TierReport {
    /// Nodes that really run on `tier`.
    pub fn nodes_on(&self, tier: SharcTier) -> usize {
        self.nodes.iter().filter(|n| n.effective == tier).count()
    }

    /// Share of uop-accounted steps in all steps of the nodes that ran armed (0 with no steps).
    pub fn uop_step_share(&self) -> f64 {
        let (u, c) = self.nodes.iter().fold((0u64, 0u64), |(u, c), n| {
            (u + n.uop.steps_uop, c + n.uop.steps_core_step)
        });
        if u + c == 0 {
            0.0
        } else {
            u as f64 / (u + c) as f64
        }
    }
}

/// Engine-side telemetry beyond the panel snapshot (`LleTelemetry`).
pub trait LleTierTelemetry {
    /// The tier report; cheap enough to call once per run (it sorts the sample series).
    fn tier_report(&self) -> TierReport;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_series_reports_nearest_rank_percentiles_max_and_total() {
        let mut s = Series::default();
        assert_eq!(s.summary(), Summary::default());
        for ns in (1..=100u64).rev() {
            s.record(ns);
        }
        let m = s.summary();
        assert_eq!(
            (m.n, m.p50, m.p99, m.max, m.total),
            (100, 51, 99, 100, 5050)
        );
        assert!(!m.truncated);
    }

    #[test]
    fn a_sample_over_u32_is_clamped_in_the_percentiles_but_not_in_max_and_total() {
        let mut s = Series::default();
        s.record(u64::from(u32::MAX) + 10);
        let m = s.summary();
        assert_eq!(
            (m.p50, m.max, m.total),
            (
                u64::from(u32::MAX),
                u64::from(u32::MAX) + 10,
                u64::from(u32::MAX) + 10
            )
        );
    }

    #[test]
    fn the_step_split_sums_field_wise_and_reads_the_engine_counters() {
        let st = UopStats {
            passes: 2,
            steps_uop: 90,
            steps_core_step: 10,
            smc: 1,
            ..UopStats::default()
        };
        let a = StepSplit::of(&st);
        assert_eq!(
            (a.passes, a.steps_uop, a.steps_core_step, a.smc),
            (2, 90, 10, 1)
        );
        let b = a.plus(&a);
        assert_eq!(
            (b.passes, b.steps_uop, b.steps_core_step, b.smc),
            (4, 180, 20, 2)
        );
    }

    #[test]
    fn the_report_counts_nodes_per_effective_tier_and_the_uop_share() {
        let node = |eff, u, c| NodeTierReport {
            name: "n".into(),
            requested: SharcTier::Uop,
            effective: eff,
            pass: Summary::default(),
            uop: StepSplit {
                steps_uop: u,
                steps_core_step: c,
                ..StepSplit::default()
            },
        };
        let r = TierReport {
            tiers: EngineTiers::BASELINE,
            arm_tick: Summary::default(),
            arm: None,
            nodes: vec![node(SharcTier::Uop, 90, 10), node(SharcTier::Interp, 0, 0)],
        };
        assert_eq!(
            (r.nodes_on(SharcTier::Uop), r.nodes_on(SharcTier::Interp)),
            (1, 1)
        );
        assert_eq!(r.uop_step_share(), 0.9);
        let empty = TierReport { nodes: vec![], ..r };
        assert_eq!(empty.uop_step_share(), 0.0);
    }
}
