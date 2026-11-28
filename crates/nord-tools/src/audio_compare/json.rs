//! JSON form of a report. Numbers are rounded to fixed decimals (see [`super::signal::round_to`])
//! so the text is identical on every platform even if the last bit of a `log10` or `sin` differs.

use super::envelope::Envelope;
use super::level::LevelStats;
use super::report::{Report, SegmentReport};
use super::signal::round_to;
use super::verdict::Check;
use serde_json::{json, Map, Value};

/// Decimals of dB, ms, percent and ratio values.
pub const DECIMALS: i32 = 3;

fn n(x: f64, d: i32) -> Value {
    json!(round_to(x, d))
}

fn opt(x: Option<f64>, d: i32) -> Value {
    x.map_or(Value::Null, |v| n(v, d))
}

fn level(l: &LevelStats) -> Value {
    json!({
        "rms_ref_db": n(l.rms_ref_db, DECIMALS),
        "rms_test_db": n(l.rms_test_db, DECIMALS),
        "rms_diff_db": n(l.rms_diff_db, DECIMALS),
        "peak_ref_db": n(l.peak_ref_db, DECIMALS),
        "peak_test_db": n(l.peak_test_db, DECIMALS),
        "peak_diff_db": n(l.peak_diff_db, DECIMALS),
        "best_gain_db": n(l.best_gain_db, DECIMALS),
        "inverted": l.inverted,
        "null_db": n(l.null_db, DECIMALS),
    })
}

fn envelope(e: &Envelope) -> Value {
    json!({
        "attack_ms": opt(e.attack_ms, DECIMALS),
        "decay_db_s": opt(e.slope_db_s, DECIMALS),
        "t60_s": opt(e.t60_s, DECIMALS),
    })
}

fn segment(s: &SegmentReport) -> Value {
    json!({
        "label": s.label,
        "start_s": n(s.start_s, 6),
        "end_s": n(s.end_s, 6),
        "frames": s.frames,
        "gap": s.gap,
        "level": level(&s.level),
        "reference_envelope": envelope(&s.ref_env),
        "test_envelope": envelope(&s.test_env),
    })
}

/// One check as a JSON object.
pub fn check(c: &Check) -> Value {
    json!({
        "name": c.name,
        "value": n(c.value, DECIMALS),
        "limit": n(c.limit, DECIMALS),
        "unit": c.unit,
        "pass": c.pass,
        "ratio": n(c.ratio, DECIMALS),
    })
}

/// The full report. Key order is alphabetical (serde_json maps are sorted), values deterministic.
pub fn report(r: &Report) -> Value {
    let bands: Vec<Value> = r
        .spectrum
        .bands
        .iter()
        .map(|b| {
            json!({
                "centre_hz": n(b.centre_hz, 2),
                "ref_db": n(b.ref_db, DECIMALS),
                "test_db": n(b.test_db, DECIMALS),
                "diff_db": n(b.diff_db, DECIMALS),
            })
        })
        .collect();
    let mut m = Map::new();
    m.insert("label".into(), json!(r.label));
    m.insert("status".into(), json!(r.status.name()));
    m.insert("sample_rate".into(), json!(r.rate));
    m.insert(
        "channels".into(),
        json!({"reference": r.channel_count[0], "test": r.channel_count[1]}),
    );
    m.insert(
        "frames".into(),
        json!({
            "reference": r.frames.ref_frames,
            "test": r.frames.test_frames,
            "compared": r.frames.compared,
            "reference_trimmed": r.frames.ref_trimmed,
            "test_trimmed": r.frames.test_trimmed,
            "length_diff_s": n(r.frames.length_diff_s, 6),
        }),
    );
    m.insert(
        "hygiene".into(),
        json!({
            "nonfinite": r.hygiene.nonfinite,
            "denormals": r.hygiene.denormals,
            "clipped": r.hygiene.clipped,
        }),
    );
    m.insert(
        "alignment".into(),
        json!({
            "lag_frames": r.alignment.lag,
            "lag_ms": n(r.alignment.lag_ms, DECIMALS),
            "correlation": n(r.alignment.correlation, 4),
            "at_search_edge": r.alignment.at_search_edge,
            "ambiguity": n(r.alignment.ambiguity, 3),
            "search_lag": r.alignment.search_lag,
        }),
    );
    m.insert("level".into(), level(&r.level));
    let ch: Vec<Value> = r
        .channels
        .iter()
        .map(|c| json!({"rms_diff_db": n(c.rms_diff_db, DECIMALS), "null_db": n(c.null_db, DECIMALS)}))
        .collect();
    m.insert("per_channel".into(), Value::Array(ch));
    m.insert(
        "spectrum".into(),
        json!({
            "bands": bands,
            "mean_diff_db": n(r.spectrum.mean_diff_db, DECIMALS),
            "mean_abs_db": n(r.spectrum.mean_abs_db, DECIMALS),
            "worst_centre_hz": opt(r.spectrum.worst.map(|i| r.spectrum.bands[i].centre_hz), 2),
            "worst_diff_db": opt(r.spectrum.worst.map(|i| r.spectrum.bands[i].diff_db), DECIMALS),
        }),
    );
    m.insert(
        "segments".into(),
        Value::Array(r.segments.iter().map(segment).collect()),
    );
    m.insert(
        "verdict".into(),
        json!({
            "pass": r.verdict.pass,
            "worst_ratio": n(r.verdict.worst_ratio, DECIMALS),
            "worst_check": r.verdict.worst_check,
            "checks": r.verdict.checks.iter().map(check).collect::<Vec<_>>(),
        }),
    );
    Value::Object(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Digest of [`golden_text`]; update only with a reviewed change of the report format or metrics.
    const GOLDEN_FNV: u64 = 11_909_270_859_749_936_046;
    use crate::audio_compare::support::{sig, synth};
    use crate::audio_compare::{compare::compare, Config};

    #[test]
    fn report_json_has_every_section_and_no_unexpected_nulls() {
        let r = compare(
            "p",
            &sig(&[synth(8_000, 0, 0.5)]),
            &sig(&[synth(8_000, 5, 0.4)]),
            &[],
            &Config::default(),
        )
        .unwrap();
        let v = report(&r);
        for k in [
            "label",
            "status",
            "alignment",
            "level",
            "spectrum",
            "segments",
            "verdict",
            "frames",
            "hygiene",
            "per_channel",
        ] {
            assert!(v.get(k).is_some(), "missing {k}");
        }
        assert_eq!(v["alignment"]["lag_frames"], 5);
        assert_eq!(v["status"], "compared");
        assert!(v["level"]["null_db"].is_number());
        assert!(v["verdict"]["checks"].as_array().unwrap().len() > 8);
    }

    /// FNV-1a 64 of the bytes (golden digests of the compact report text).
    fn fnv1a64(b: &[u8]) -> u64 {
        b.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| {
            (h ^ u64::from(*x)).wrapping_mul(0x100_0000_01b3)
        })
    }

    fn golden_text() -> String {
        // Reference, plus the same note 19 frames late, at 0.7 times the gain, with LCG noise.
        let mut test = synth(12_000, 119, 0.35);
        for (v, e) in test
            .iter_mut()
            .zip(crate::band_response::noise(12_000, 5, 0.002))
        {
            *v += e;
        }
        let r = compare(
            "golden",
            &sig(&[synth(12_000, 100, 0.5)]),
            &sig(&[test]),
            &[],
            &Config::default(),
        )
        .unwrap();
        serde_json::to_string(&report(&r)).unwrap()
    }

    /// The JSON of one synthetic pair is reproducible bit for bit: same text on every run and,
    /// by construction (fixed FFT size, window, sequential sums, rounded output), on every platform.
    #[test]
    fn golden_digest_of_the_synthetic_pair_report() {
        let text = golden_text();
        assert_eq!(text, golden_text());
        assert_eq!(
            fnv1a64(text.as_bytes()),
            GOLDEN_FNV,
            "report text changed:\n{text}"
        );
    }

    #[test]
    fn rounding_normalises_negative_zero_and_options_become_null() {
        assert_eq!(n(-0.0004, 3).to_string(), "0.0");
        assert_eq!(opt(None, 3), Value::Null);
        assert_eq!(opt(Some(1.23456), 2).to_string(), "1.23");
    }
}
