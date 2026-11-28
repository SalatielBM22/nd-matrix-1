//! Pass/fail evaluation: every metric becomes a [`Check`] with a normalised error ratio.
//!
//! `ratio` is the measured error over its limit, so 1.0 sits exactly on the limit and a larger
//! value is worse: `|value| / limit` for magnitude limits, residual-over-limit-residual (a linear
//! amplitude ratio) for the null depth, and [`FLAG_RATIO`] for a failed yes/no check. Ratios are
//! capped at [`RATIO_CAP`] so a zero limit never produces `inf`. The worst ratio of a report is
//! the key `--batch` sorts by.

use super::config::Thresholds;
use super::report::{Report, SegmentReport, Status};

/// Largest ratio reported (finite stand-in for "unbounded").
/// ASSUMED: tool convention, three orders of magnitude over any limit.
pub const RATIO_CAP: f64 = 1_000.0;

/// Ratio of a failed yes/no check (silence gap, non-finite samples, missing envelope metric).
pub const FLAG_RATIO: f64 = RATIO_CAP;

/// Smallest limit a ratio is divided by (keeps a limit of 0 finite).
const LIMIT_FLOOR: f64 = 1e-9;

/// One evaluated metric.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    /// Metric name (`segment-label.` prefixed for note segments).
    pub name: String,
    /// Measured value.
    pub value: f64,
    /// Limit it was held to.
    pub limit: f64,
    /// Unit text of `value` and `limit`.
    pub unit: &'static str,
    /// Within the limit.
    pub pass: bool,
    /// Normalised error, 0 for a perfect match, 1 on the limit.
    pub ratio: f64,
}

/// Verdict of one report.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Verdict {
    /// Every check passed.
    pub pass: bool,
    /// All checks in evaluation order.
    pub checks: Vec<Check>,
    /// Largest `ratio` (0 with no checks).
    pub worst_ratio: f64,
    /// Name of the check with the largest ratio (first on ties; empty with no checks).
    pub worst_check: String,
}

fn upper(name: &str, value: f64, limit: f64, unit: &'static str) -> Check {
    let ratio = if value <= 0.0 {
        0.0
    } else {
        (value / limit.max(LIMIT_FLOOR)).min(RATIO_CAP)
    };
    Check {
        name: name.into(),
        value,
        limit,
        unit,
        pass: value <= limit,
        ratio,
    }
}

fn magnitude(name: &str, value: f64, limit: f64, unit: &'static str) -> Check {
    Check {
        value,
        ..upper(name, value.abs(), limit, unit)
    }
}

fn null(name: &str, null_db: f64, limit_db: f64) -> Check {
    Check {
        name: name.into(),
        value: null_db,
        limit: limit_db,
        unit: "dB",
        pass: null_db <= limit_db,
        ratio: 10f64.powf((null_db - limit_db) / 20.0).min(RATIO_CAP),
    }
}

fn flag(name: &str, bad: bool, value: f64) -> Check {
    Check {
        name: name.into(),
        value,
        limit: 0.0,
        unit: "",
        pass: !bad,
        ratio: if bad { FLAG_RATIO } else { 0.0 },
    }
}

fn level_checks(out: &mut Vec<Check>, p: &str, l: &super::level::LevelStats, th: &Thresholds) {
    out.push(magnitude(
        &format!("{p}rms_diff_db"),
        l.rms_diff_db,
        th.max_level_db,
        "dB",
    ));
    out.push(magnitude(
        &format!("{p}peak_diff_db"),
        l.peak_diff_db,
        th.max_peak_db,
        "dB",
    ));
    out.push(null(&format!("{p}null_db"), l.null_db, th.max_null_db));
}

/// How a metric present on both sides is compared.
struct Rule {
    /// Check name (after the prefix).
    what: &'static str,
    /// Largest accepted difference.
    limit: f64,
    /// Difference as a percentage of the reference value instead of an absolute difference.
    relative: bool,
    unit: &'static str,
}

fn pair_checks(out: &mut Vec<Check>, p: &str, ab: (Option<f64>, Option<f64>), rule: &Rule) {
    let what = rule.what;
    match ab {
        (Some(x), Some(y)) => {
            let d = if rule.relative {
                (y - x).abs() / x.max(1e-9) * 100.0
            } else {
                (y - x).abs()
            };
            out.push(upper(&format!("{p}{what}"), d, rule.limit, rule.unit));
        }
        (None, None) => {}
        (x, _) => out.push(flag(
            &format!(
                "{p}{what}_only_in_{}",
                if x.is_some() { "reference" } else { "test" }
            ),
            true,
            1.0,
        )),
    }
}

fn segment_checks(out: &mut Vec<Check>, s: &SegmentReport, th: &Thresholds) {
    let p = if s.implicit {
        String::new()
    } else {
        format!("{}.", s.label)
    };
    if !s.implicit {
        out.push(flag(
            &format!("{p}segment_empty"),
            s.frames == 0,
            s.frames as f64,
        ));
        out.push(flag(
            &format!("{p}segment_gap"),
            s.gap,
            f64::from(u8::from(s.gap)),
        ));
        level_checks(out, &p, &s.level, th);
    }
    let attack = Rule {
        what: "attack_diff_ms",
        limit: th.max_attack_ms,
        relative: false,
        unit: "ms",
    };
    let t60 = Rule {
        what: "t60_diff_pct",
        limit: th.max_t60_pct,
        relative: true,
        unit: "%",
    };
    pair_checks(
        out,
        &p,
        (s.ref_env.attack_ms, s.test_env.attack_ms),
        &attack,
    );
    pair_checks(out, &p, (s.ref_env.t60_s, s.test_env.t60_s), &t60);
}

/// Evaluates `r` (its own `verdict` field is ignored) against `th`.
pub fn evaluate(r: &Report, th: &Thresholds) -> Verdict {
    let mut c = Vec::new();
    let bad = r.hygiene.nonfinite[0] + r.hygiene.nonfinite[1];
    c.push(flag("nonfinite_samples", bad > 0, bad as f64));
    c.push(flag(
        "silence_gap",
        r.status.is_gap(),
        f64::from(u8::from(r.status.is_gap())),
    ));
    c.push(magnitude(
        "lag_frames",
        r.alignment.lag as f64,
        th.max_lag,
        "frames",
    ));
    c.push(flag(
        "lag_at_search_edge",
        r.alignment.at_search_edge,
        f64::from(u8::from(r.alignment.at_search_edge)),
    ));
    c.push(upper(
        "length_diff_s",
        r.frames.length_diff_s,
        th.max_length_diff_s,
        "s",
    ));
    c.push(flag(
        "no_overlap",
        r.frames.compared == 0 && r.status != Status::Exact,
        r.frames.compared as f64,
    ));
    level_checks(&mut c, "", &r.level, th);
    if !r.channels.is_empty() {
        let worst = |f: fn(&super::report::ChannelStats) -> f64| {
            r.channels.iter().map(f).fold(f64::MIN, f64::max)
        };
        c.push(upper(
            "channel_rms_diff_db",
            worst(|s| s.rms_diff_db.abs()),
            th.max_level_db,
            "dB",
        ));
        c.push(null(
            "channel_null_db",
            worst(|s| s.null_db),
            th.max_null_db,
        ));
    }
    c.push(upper(
        "band_mean_abs_db",
        r.spectrum.mean_abs_db,
        th.max_band_mean_db,
        "dB",
    ));
    c.push(upper(
        "band_worst_abs_db",
        r.spectrum.worst_abs_db(),
        th.max_band_db,
        "dB",
    ));
    let extra = r.hygiene.clipped[1] as f64 - r.hygiene.clipped[0] as f64;
    c.push(upper(
        "extra_clipped_samples",
        extra,
        th.max_extra_clips,
        "samples",
    ));
    for s in &r.segments {
        segment_checks(&mut c, s, th);
    }
    let (mut worst_ratio, mut worst_check) = (0.0, String::new());
    for k in &c {
        if k.ratio > worst_ratio {
            (worst_ratio, worst_check) = (k.ratio, k.name.clone());
        }
    }
    Verdict {
        pass: c.iter().all(|k| k.pass),
        checks: c,
        worst_ratio,
        worst_check,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn magnitude_checks_pass_on_the_limit_and_scale_linearly() {
        let ok = magnitude("x", -1.0, 1.0, "dB");
        assert!(ok.pass && (ok.ratio - 1.0).abs() < 1e-12 && ok.value == -1.0);
        let bad = magnitude("x", 3.0, 1.5, "dB");
        assert!(!bad.pass && (bad.ratio - 2.0).abs() < 1e-12);
        assert_eq!(magnitude("x", 0.0, 1.0, "dB").ratio, 0.0);
    }

    #[test]
    fn zero_limits_stay_finite_and_capped() {
        let c = upper("clips", 5.0, 0.0, "samples");
        assert!(!c.pass && c.ratio == RATIO_CAP);
        assert!(upper("clips", 0.0, 0.0, "samples").pass);
        assert!(upper("clips", -3.0, 0.0, "samples").pass);
    }

    #[test]
    fn null_ratio_is_the_linear_residual_over_the_limit_residual() {
        let at = null("n", -20.0, -20.0);
        assert!(at.pass && (at.ratio - 1.0).abs() < 1e-12);
        let worse = null("n", -14.0, -20.0);
        assert!(!worse.pass && (worse.ratio - 10f64.powf(0.3)).abs() < 1e-9);
        let perfect = null("n", -120.0, -20.0);
        assert!(perfect.pass && perfect.ratio < 1e-4);
        assert_eq!(null("n", 120.0, -20.0).ratio, RATIO_CAP);
    }

    #[test]
    fn flags_and_pair_checks() {
        assert!(flag("f", false, 0.0).pass && flag("f", true, 1.0).ratio == FLAG_RATIO);
        let rel = Rule {
            what: "t60_diff_pct",
            limit: 20.0,
            relative: true,
            unit: "%",
        };
        let abs = Rule {
            what: "a",
            limit: 1.0,
            relative: false,
            unit: "ms",
        };
        let mut v = Vec::new();
        pair_checks(&mut v, "", (Some(10.0), Some(12.0)), &rel);
        assert!((v[0].value - 20.0).abs() < 1e-9 && v[0].pass);
        pair_checks(&mut v, "n.", (None, None), &abs);
        assert_eq!(v.len(), 1);
        pair_checks(&mut v, "n.", (Some(1.0), None), &abs);
        assert_eq!(v[1].name, "n.a_only_in_reference");
        assert!(!v[1].pass);
        pair_checks(&mut v, "", (None, Some(1.0)), &abs);
        assert_eq!(v[2].name, "a_only_in_test");
    }
}
