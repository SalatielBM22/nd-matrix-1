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
use std::sync::atomic::{AtomicU64, Ordering};

/// Nanosecond samples of one repeated event (an ARM tick, a SHARC pass) in a fixed log histogram:
/// 16 buckets per power of two, so a sample above 15 ns lands in a bucket at most 6.25 % wide and
/// the reported p50 / p99 are bucket upper bounds, at most 6.25 % above the sample (exact below
/// 32 ns). `max` and the total are exact. Recording is a few relaxed atomic adds: no lock, no
/// allocation after `new`, so it is safe on the pass path and shareable between threads.
#[derive(Debug)]
pub struct Series {
    buckets: Box<[AtomicU64]>,
    count: AtomicU64,
    total: AtomicU64,
    max: AtomicU64,
}

/// Buckets of a [`Series`]: 16 exact ones (0..=15) and 16 per octave from 2^4 to 2^63.
const BUCKETS: usize = 16 + 60 * 16;

/// Bucket of `ns`.
fn bucket_of(ns: u64) -> usize {
    if ns < 16 {
        return ns as usize;
    }
    let octave = 63 - ns.leading_zeros() as usize;
    let shift = octave - 4;
    16 + shift * 16 + ((ns >> shift) & 15) as usize
}

/// Largest value that falls in bucket `i`.
fn bucket_top(i: usize) -> u64 {
    if i < 16 {
        return i as u64;
    }
    let shift = (i - 16) / 16;
    let sub = ((i - 16) % 16) as u64;
    let lo = (16 + sub) << shift;
    lo + ((1u64 << shift) - 1)
}

impl Default for Series {
    fn default() -> Self {
        Self {
            buckets: (0..BUCKETS).map(|_| AtomicU64::new(0)).collect(),
            count: AtomicU64::new(0),
            total: AtomicU64::new(0),
            max: AtomicU64::new(0),
        }
    }
}

/// Distribution of a [`Series`], nanoseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Events seen.
    pub n: u64,
    /// Bucket upper bounds, at most 6.25 % above the sample (see [`Series`]).
    pub p50: u64,
    pub p99: u64,
    /// Exact.
    pub max: u64,
    /// Sum over all events (exact).
    pub total: u64,
}

impl Series {
    /// Records one event of `ns` nanoseconds.
    pub fn record(&self, ns: u64) {
        self.buckets[bucket_of(ns)].fetch_add(1, Ordering::Relaxed);
        self.count.fetch_add(1, Ordering::Relaxed);
        self.total.fetch_add(ns, Ordering::Relaxed);
        self.max.fetch_max(ns, Ordering::Relaxed);
    }

    /// Forgets every sample.
    pub fn reset(&self) {
        for b in self.buckets.iter() {
            b.store(0, Ordering::Relaxed);
        }
        for c in [&self.count, &self.total, &self.max] {
            c.store(0, Ordering::Relaxed);
        }
    }

    /// p50, p99 and max (nearest rank over the buckets, as `pass_sched::summarize`).
    pub fn summary(&self) -> Summary {
        let n = self.count.load(Ordering::Relaxed);
        let max = self.max.load(Ordering::Relaxed);
        let at = |q: f64| {
            if n == 0 {
                return 0;
            }
            let rank = ((n - 1) as f64 * q).round() as u64;
            let mut seen = 0;
            for (i, b) in self.buckets.iter().enumerate() {
                seen += b.load(Ordering::Relaxed);
                if seen > rank {
                    return bucket_top(i).min(max);
                }
            }
            max
        };
        Summary {
            n,
            p50: at(0.5),
            p99: at(0.99),
            max,
            total: self.total.load(Ordering::Relaxed),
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

    /// The fields in declaration order, for storage in atomics.
    pub fn to_array(&self) -> [u64; 8] {
        [
            self.passes,
            self.steps_uop,
            self.steps_interp_uop,
            self.steps_core_step,
            self.steps_native,
            self.translations,
            self.smc,
            self.maintain_calls,
        ]
    }

    /// Inverse of [`StepSplit::to_array`].
    pub fn from_array(a: [u64; 8]) -> Self {
        Self {
            passes: a[0],
            steps_uop: a[1],
            steps_interp_uop: a[2],
            steps_core_step: a[3],
            steps_native: a[4],
            translations: a[5],
            smc: a[6],
            maintain_calls: a[7],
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
    /// Native blocks really ran (`uop.steps_native > 0`). False on a `Native` node means it ran
    /// tier 1: the native tier degrades there (stub, or a host that cannot run native code).
    pub native_active: bool,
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
    fn small_samples_are_exact_and_larger_ones_are_within_one_sixteenth() {
        for ns in 0..64u64 {
            let (lo, hi) = (bucket_top(bucket_of(ns)), bucket_of(ns));
            assert!(lo >= ns && hi < BUCKETS);
            assert!(ns >= 32 || lo == ns, "{ns} is exact below 32: {lo}");
        }
        for ns in [
            100u64,
            999,
            12_345,
            1_000_000,
            3_333_333_333,
            u64::MAX / 3,
            u64::MAX,
        ] {
            let top = bucket_top(bucket_of(ns));
            assert!(
                top >= ns && (top - ns) as f64 <= ns as f64 / 16.0,
                "{ns} -> {top}"
            );
        }
        assert_eq!(bucket_of(u64::MAX), BUCKETS - 1);
        // buckets are in order and do not overlap
        assert!((1..BUCKETS).all(|i| bucket_top(i) > bucket_top(i - 1)));
    }

    #[test]
    fn a_series_reports_percentiles_max_and_total_without_allocating_per_sample() {
        let s = Series::default();
        assert_eq!(s.summary(), Summary::default());
        for ns in (1..=100u64).rev() {
            s.record(ns);
        }
        let m = s.summary();
        assert_eq!((m.n, m.max, m.total), (100, 100, 5050));
        assert!((51..=54).contains(&m.p50), "{m:?}");
        assert!((99..=100).contains(&m.p99), "{m:?}");
        s.reset();
        assert_eq!(s.summary(), Summary::default());
        s.record(7);
        assert_eq!(
            s.summary(),
            Summary {
                n: 1,
                p50: 7,
                p99: 7,
                max: 7,
                total: 7
            }
        );
    }

    #[test]
    fn concurrent_recording_keeps_every_sample_in_n_total_and_the_buckets() {
        const THREADS: u64 = 8;
        const PER: u64 = 5_000;
        let s = std::sync::Arc::new(Series::default());
        let handles: Vec<_> = (0..THREADS)
            .map(|t| {
                let s = s.clone();
                std::thread::spawn(move || {
                    for k in 0..PER {
                        // values spread over many buckets, one thread each strides differently
                        s.record(1 + (k * (t + 3)) % 100_000);
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        let want_total: u64 = (0..THREADS)
            .map(|t| (0..PER).map(|k| 1 + (k * (t + 3)) % 100_000).sum::<u64>())
            .sum();
        let want_max = (0..THREADS)
            .flat_map(|t| (0..PER).map(move |k| 1 + (k * (t + 3)) % 100_000))
            .max()
            .unwrap();
        let m = s.summary();
        assert_eq!((m.n, m.total, m.max), (THREADS * PER, want_total, want_max));
        let in_buckets: u64 = s.buckets.iter().map(|b| b.load(Ordering::Relaxed)).sum();
        assert_eq!(
            in_buckets,
            THREADS * PER,
            "every sample is in exactly one bucket"
        );
        assert!(m.p50 <= m.p99 && m.p99 <= m.max);
    }

    #[test]
    fn a_huge_sample_keeps_exact_max_and_total_and_a_percentile_clamped_to_max() {
        let s = Series::default();
        s.record(u64::from(u32::MAX) + 10);
        let m = s.summary();
        assert_eq!(m.max, u64::from(u32::MAX) + 10);
        assert_eq!(m.total, m.max);
        assert!(m.p50 <= m.max && m.p50 as f64 >= m.max as f64 * (15.0 / 16.0));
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
        assert_eq!(StepSplit::from_array(a.to_array()), a);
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
            native_active: false,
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
