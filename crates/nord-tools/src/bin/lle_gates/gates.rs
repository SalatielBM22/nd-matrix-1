//! Wall-clock gates of `lle-gates`, from the rows of one SHARC core. The structural gates (G2 counts,
//! K3 model) stay in `tools/uop_gates.py`, which reads the counters this tool writes with
//! `--uop-reports` (counts only, so the verdict does not depend on the host).
//!
//! The rows are `docs/research/sharc-compiler-design.md` section 12 (G3 and G3-RT); every threshold
//! below is that table's number, an ASSUMED decision threshold and not a measurement.

use crate::stats::Band;

/// G3: the uop pass must be at least this much faster than the v1 AOT pass (design row G3).
pub const G3_MIN_SPEEDUP: f64 = 1.4;
/// G3: ORG Core2 pass in microseconds at that speedup (v1 is 161 us; 161 / 1.4 = 115).
pub const G3_ORG_MAX_US: f64 = 115.0;
/// G3-RT: a steady pass may take this many budgets (design row G3-RT).
pub const G3_RT_BUDGETS: f64 = 1.3;

#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Pass,
    Fail,
    /// The number is there but the host was loaded: no verdict.
    Indicative,
    /// A row the gate needs is missing.
    NotApplicable(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct GateResult {
    pub gate: &'static str,
    pub value: String,
    pub limit: String,
    pub verdict: Verdict,
}

impl GateResult {
    pub fn line(&self) -> String {
        let v = match &self.verdict {
            Verdict::Pass => "PASS".to_string(),
            Verdict::Fail => "FAIL".to_string(),
            Verdict::Indicative => "INDICATIVE (host loaded)".to_string(),
            Verdict::NotApplicable(why) => format!("n/a: {why}"),
        };
        format!("{v} {} = {} (limit {})", self.gate, self.value, self.limit)
    }
}

/// The bands (median of per-run median pass time, microseconds) of the engines of one core.
#[derive(Clone, Copy, Debug, Default)]
pub struct CoreBands {
    pub aot: Option<Band>,
    pub uop: Option<Band>,
}

fn decide(ok: bool, valid: bool) -> Verdict {
    match (valid, ok) {
        (false, _) => Verdict::Indicative,
        (true, true) => Verdict::Pass,
        (true, false) => Verdict::Fail,
    }
}

/// A speedup gate: `fast` must beat `slow` by `min` and the bands must not overlap.
fn speedup(
    gate: &'static str,
    label: &str,
    slow: Band,
    fast: Band,
    min: f64,
    valid: bool,
) -> GateResult {
    let ratio = slow.median / fast.median.max(f64::MIN_POSITIVE);
    let clear = fast.below(&slow);
    GateResult {
        gate,
        value: format!(
            "x{ratio:.2} ({label}, ranges {})",
            if clear { "apart" } else { "overlap" }
        ),
        limit: format!(">= x{min}, ranges apart"),
        verdict: decide(ratio >= min && clear, valid),
    }
}

/// G3, G3 absolute (ORG only) and G3-RT for one core. `valid` is false when the host load made
/// the timings unusable: the values are then reported as indicative only.
pub fn sharc_gates(
    core: &str,
    b: &CoreBands,
    budget_us: f64,
    valid: bool,
    is_org: bool,
) -> Vec<GateResult> {
    let mut out = Vec::new();
    let Some(uop) = b.uop else {
        let why = || Verdict::NotApplicable("no uop row".into());
        for gate in ["G3 speedup over AOT", "G3-RT pass vs budget"] {
            out.push(GateResult {
                gate,
                value: core.into(),
                limit: String::new(),
                verdict: why(),
            });
        }
        return out;
    };
    out.push(match b.aot {
        None => GateResult {
            gate: "G3 speedup over AOT",
            value: core.into(),
            limit: format!(">= x{G3_MIN_SPEEDUP}"),
            verdict: Verdict::NotApplicable("no aot row (needs an AOT tag)".into()),
        },
        Some(aot) => speedup("G3 speedup over AOT", core, aot, uop, G3_MIN_SPEEDUP, valid),
    });
    if is_org {
        out.push(GateResult {
            gate: "G3 ORG pass",
            value: format!("{:.1} us", uop.median),
            limit: format!("<= {G3_ORG_MAX_US} us"),
            verdict: decide(uop.median <= G3_ORG_MAX_US, valid),
        });
    }
    let rt = G3_RT_BUDGETS * budget_us;
    out.push(GateResult {
        gate: "G3-RT pass vs budget",
        value: format!("{:.1} us ({core})", uop.median),
        limit: format!("<= {rt:.1} us ({G3_RT_BUDGETS} x budget)"),
        verdict: decide(uop.median <= rt, valid),
    });
    out
}

/// ARM0 G2 (tier 2 over tier 1): `arm0-jit-design.md` section 13, "A/B heavy ticks T2 >= 1.35x T1,
/// ranges not overlapping". ASSUMED proxy for "heavy ticks": the p99 tick of each run, taken over the
/// ticks of `sb` in which no trace was built (a cold `SbState` builds its traces inside the first
/// ticks, which would bias the A/B against it) against all ticks of `noskip` (which builds none).
pub const ARM_G2_MIN_SPEEDUP: f64 = 1.35;
/// The tick deadline in microseconds (1 ms framing).
pub const ARM_TICK_US: f64 = 1000.0;

/// Per-run bands (microseconds) of one ARM row.
#[derive(Clone, Copy, Debug)]
pub struct ArmBands {
    pub p99: Band,
    pub max: Band,
    /// p99 over the ticks without a trace build, for the trace tier.
    pub steady_p99: Option<Band>,
}

/// The ARM gates of one budget from the `noskip` and `sb` rows. "Heavy tick under 1 ms" is the
/// design's every tick: it gates on the max of the worst run (the load log decides whether the run
/// is clean), with p99 beside it.
pub fn arm_gates(noskip: Option<ArmBands>, sb: Option<ArmBands>, valid: bool) -> Vec<GateResult> {
    let na = |gate, why: &str| GateResult {
        gate,
        value: String::new(),
        limit: String::new(),
        verdict: Verdict::NotApplicable(why.into()),
    };
    let Some(sb) = sb else {
        return vec![
            na("ARM G2 sb over noskip", "no sb row"),
            na("ARM heavy tick under 1 ms", "no sb row"),
        ];
    };
    let mut out = vec![match noskip {
        Some(t1) => speedup(
            "ARM G2 sb over noskip",
            if sb.steady_p99.is_some() {
                "p99 tick, sb without trace builds"
            } else {
                "p99 tick"
            },
            t1.p99,
            sb.steady_p99.unwrap_or(sb.p99),
            ARM_G2_MIN_SPEEDUP,
            valid,
        ),
        None => na("ARM G2 sb over noskip", "no noskip row"),
    }];
    out.push(GateResult {
        gate: "ARM heavy tick under 1 ms",
        value: format!(
            "max {:.0} us (worst run), p99 {:.0} us (sb, every tick)",
            sb.max.max, sb.p99.median
        ),
        limit: format!("max < {ARM_TICK_US} us"),
        verdict: decide(sb.max.max < ARM_TICK_US, valid),
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn band(lo: f64, med: f64, hi: f64) -> Band {
        Band {
            min: lo,
            median: med,
            max: hi,
        }
    }

    fn find<'a>(r: &'a [GateResult], gate: &str) -> &'a GateResult {
        r.iter().find(|g| g.gate == gate).unwrap()
    }

    #[test]
    fn a_clear_speedup_and_a_fast_pass_pass_every_gate() {
        let b = CoreBands {
            aot: Some(band(158.0, 161.0, 165.0)),
            uop: Some(band(54.0, 55.0, 57.0)),
        };
        let r = sharc_gates("ORG Core2", &b, 46.08, true, true);
        assert_eq!(r.len(), 3);
        assert!(r.iter().all(|g| g.verdict == Verdict::Pass), "{r:?}");
        assert!(find(&r, "G3 speedup over AOT").value.starts_with("x2.93"));
    }

    #[test]
    fn a_speedup_inside_the_noise_does_not_pass_even_when_the_ratio_is_high_enough() {
        let b = CoreBands {
            aot: Some(band(60.0, 100.0, 150.0)),
            uop: Some(band(50.0, 60.0, 110.0)),
        };
        let r = sharc_gates("PNO Core2", &b, 46.08, true, false);
        let g = find(&r, "G3 speedup over AOT");
        assert!(g.value.contains("overlap"), "{}", g.value);
        assert_eq!(g.verdict, Verdict::Fail);
    }

    #[test]
    fn a_speedup_below_1_4_and_a_slow_pass_fail() {
        let b = CoreBands {
            aot: Some(band(159.0, 161.0, 162.0)),
            uop: Some(band(129.0, 130.0, 131.0)),
        };
        let r = sharc_gates("ORG Core2", &b, 46.08, true, true);
        assert_eq!(find(&r, "G3 speedup over AOT").verdict, Verdict::Fail);
        assert_eq!(find(&r, "G3 ORG pass").verdict, Verdict::Fail);
        assert_eq!(find(&r, "G3-RT pass vs budget").verdict, Verdict::Fail);
    }

    #[test]
    fn the_rt_limit_is_1_3_budgets_and_the_org_row_exists_only_for_org() {
        let b = CoreBands {
            aot: None,
            uop: Some(band(59.0, 59.9, 60.0)),
        };
        let r = sharc_gates("PNO Core2", &b, 46.08, true, false);
        assert_eq!(r.len(), 2, "no ORG row for another core");
        assert_eq!(
            find(&r, "G3-RT pass vs budget").verdict,
            Verdict::Pass,
            "59.9 <= 59.904"
        );
        assert!(matches!(
            find(&r, "G3 speedup over AOT").verdict,
            Verdict::NotApplicable(_)
        ));
    }

    #[test]
    fn a_loaded_host_gives_indicative_numbers_and_no_verdict() {
        let b = CoreBands {
            aot: Some(band(160.0, 161.0, 162.0)),
            uop: Some(band(50.0, 51.0, 52.0)),
        };
        for g in sharc_gates("ORG Core2", &b, 46.08, false, true) {
            assert_eq!(g.verdict, Verdict::Indicative, "{g:?}");
            assert!(g.line().contains("INDICATIVE"));
        }
    }

    #[test]
    fn without_a_uop_row_nothing_is_decided() {
        let r = sharc_gates("ORG Core2", &CoreBands::default(), 46.08, true, true);
        assert!(r
            .iter()
            .all(|g| matches!(g.verdict, Verdict::NotApplicable(_))));
        assert!(r[0].line().starts_with("n/a"));
    }

    fn arm(p99: Band, max: Band, steady: Option<Band>) -> ArmBands {
        ArmBands {
            p99,
            max,
            steady_p99: steady,
        }
    }

    #[test]
    fn the_arm_gates_need_a_clear_1_35_speedup_and_every_tick_under_one_millisecond() {
        let t1 = arm(
            band(1500.0, 1600.0, 1700.0),
            band(1800.0, 1900.0, 2000.0),
            None,
        );
        let fast = arm(band(700.0, 720.0, 740.0), band(800.0, 850.0, 900.0), None);
        let g = arm_gates(Some(t1), Some(fast), true);
        assert!(g.iter().all(|x| x.verdict == Verdict::Pass), "{g:?}");
        assert!(g[0].value.starts_with("x2.22"), "{}", g[0].value);
        // a p99 under a millisecond is not enough: one late tick in the worst run fails the gate
        let late = arm(band(700.0, 720.0, 740.0), band(800.0, 900.0, 1250.0), None);
        let g = arm_gates(Some(t1), Some(late), true);
        assert_eq!(g[1].verdict, Verdict::Fail, "{}", g[1].value);
        assert!(g[1].value.contains("max 1250") && g[1].value.contains("p99 720"));
        let slow = arm(
            band(1300.0, 1350.0, 1400.0),
            band(1400.0, 1450.0, 1500.0),
            None,
        );
        let g = arm_gates(Some(t1), Some(slow), true);
        assert_eq!(
            (&g[0].verdict, &g[1].verdict),
            (&Verdict::Fail, &Verdict::Fail)
        );
    }

    #[test]
    fn the_g2_ratio_uses_the_build_free_p99_of_sb_and_a_true_disjointness_rule() {
        let t1 = arm(
            band(1500.0, 1600.0, 1700.0),
            band(1800.0, 1900.0, 2000.0),
            None,
        );
        // all-tick p99 of sb is inflated by trace building; its steady p99 is what the gate reads
        let sb = arm(
            band(1400.0, 1500.0, 1600.0),
            band(1700.0, 1800.0, 1900.0),
            Some(band(600.0, 650.0, 700.0)),
        );
        let g = arm_gates(Some(t1), Some(sb), true);
        assert_eq!(g[0].verdict, Verdict::Pass, "{}", g[0].value);
        assert!(
            g[0].value.contains("without trace builds"),
            "{}",
            g[0].value
        );
        // medians x2 apart, but the ranges overlap (100 >= 95): the label and the verdict agree
        let t1 = arm(band(95.0, 110.0, 111.0), band(1.0, 1.0, 1.0), None);
        let sb = arm(band(10.0, 20.0, 100.0), band(1.0, 1.0, 1.0), None);
        let g = arm_gates(Some(t1), Some(sb), true);
        assert!(g[0].value.contains("overlap"), "{}", g[0].value);
        assert_eq!(g[0].verdict, Verdict::Fail);
    }

    #[test]
    fn the_arm_gates_are_indicative_on_a_loaded_host_and_n_a_without_rows() {
        let b = arm(band(700.0, 720.0, 740.0), band(800.0, 850.0, 900.0), None);
        let t1 = arm(band(1500.0, 1600.0, 1700.0), band(1.0, 1.0, 1.0), None);
        let g = arm_gates(Some(t1), Some(b), false);
        assert!(g.iter().all(|x| x.verdict == Verdict::Indicative));
        assert!(arm_gates(None, None, true)
            .iter()
            .all(|x| matches!(x.verdict, Verdict::NotApplicable(_))));
        assert!(matches!(
            arm_gates(None, Some(b), true)[0].verdict,
            Verdict::NotApplicable(_)
        ));
    }
}
