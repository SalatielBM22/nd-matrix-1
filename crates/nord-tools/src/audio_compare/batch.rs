//! Batch mode: a JSON manifest of pairs scored in one run, one table, one summary.
//!
//! ```json
//! {"thresholds": {"max-null-db": -30},
//!  "pairs": [{"label": "piano C4 v64", "reference": "a.wav", "test": "b.wav",
//!             "notes": [{"label": "C4", "start_s": 0.1, "end_s": 2.0}],
//!             "thresholds": {"max-t60-pct": 30}}]}
//! ```
//!
//! A bare array of pairs is accepted too. `notes` is an inline list or the path of a note file.
//! Relative paths resolve against the manifest's directory. Pairs that cannot be read are
//! reported as errors (ratio [`ERROR_RATIO`]) and never stop the run.

use super::compare::compare;
use super::config::Config;
use super::files::{load_notes, load_signal};
use super::json;
use super::notes::{parse_notes, Note};
use super::report::Report;
use super::verdict::RATIO_CAP;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Sort key of a pair that could not be scored (same as a failed yes/no check).
pub const ERROR_RATIO: f64 = RATIO_CAP;

/// Note list of a pair.
#[derive(Debug, Clone, PartialEq)]
pub enum NotesSpec {
    /// Inline list.
    Inline(Vec<Note>),
    /// Path of a note file.
    File(String),
}

/// One manifest entry.
#[derive(Debug, Clone, PartialEq)]
pub struct PairSpec {
    /// Row name.
    pub label: String,
    /// Reference WAV path.
    pub reference: String,
    /// Test WAV path.
    pub test: String,
    /// Optional note list.
    pub notes: Option<NotesSpec>,
    /// Per-pair setting overrides.
    pub settings: Map<String, Value>,
}

/// A parsed manifest.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    /// Manifest-wide setting overrides.
    pub settings: Map<String, Value>,
    /// The pairs in file order.
    pub pairs: Vec<PairSpec>,
}

/// Result of one pair.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Scored.
    Done(Box<Report>),
    /// Could not be scored: `(label, message)`.
    Failed(String, String),
}

impl Outcome {
    /// Pair label.
    pub fn label(&self) -> &str {
        match self {
            Self::Done(r) => &r.label,
            Self::Failed(l, _) => l,
        }
    }

    /// Sort key: worst check ratio, or [`ERROR_RATIO`] for an error.
    pub fn ratio(&self) -> f64 {
        match self {
            Self::Done(r) => r.verdict.worst_ratio,
            Self::Failed(..) => ERROR_RATIO,
        }
    }

    /// Passed (an error never passes).
    pub fn pass(&self) -> bool {
        matches!(self, Self::Done(r) if r.verdict.pass)
    }
}

/// Parses a manifest value.
pub fn parse_manifest(v: &Value) -> Result<Manifest, String> {
    let (settings, list) = match v {
        Value::Array(_) => (Map::new(), v),
        Value::Object(o) => (
            match o.get("thresholds") {
                None => Map::new(),
                Some(Value::Object(m)) => m.clone(),
                Some(_) => return Err("\"thresholds\" must be an object".into()),
            },
            o.get("pairs")
                .ok_or("manifest object needs a \"pairs\" array")?,
        ),
        _ => return Err("manifest must be an array or an object".into()),
    };
    let list = list.as_array().ok_or("\"pairs\" must be an array")?;
    if list.is_empty() {
        return Err("manifest has no pairs".into());
    }
    let mut pairs = Vec::new();
    for (i, p) in list.iter().enumerate() {
        let text = |k: &str| {
            p.get(k)
                .and_then(Value::as_str)
                .map(String::from)
                .ok_or(format!("pair {i}: \"{k}\" must be a string"))
        };
        let notes = match p.get("notes") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(NotesSpec::File(s.clone())),
            Some(n) => Some(NotesSpec::Inline(
                parse_notes(n).map_err(|e| format!("pair {i}: {e}"))?,
            )),
        };
        let settings = match p.get("thresholds") {
            None => Map::new(),
            Some(Value::Object(m)) => m.clone(),
            Some(_) => return Err(format!("pair {i}: \"thresholds\" must be an object")),
        };
        pairs.push(PairSpec {
            label: p
                .get("label")
                .and_then(Value::as_str)
                .map_or_else(|| format!("pair{i}"), String::from),
            reference: text("reference")?,
            test: text("test")?,
            notes,
            settings,
        });
    }
    Ok(Manifest { settings, pairs })
}

fn resolve(base: &Path, p: &str) -> PathBuf {
    base.join(p)
}

fn run_pair(
    p: &PairSpec,
    base: &Path,
    cfg: &Config,
    cli: &[(String, String)],
) -> Result<Report, String> {
    let mut cfg = cfg.clone();
    cfg.apply_json(&p.settings)?;
    for (k, v) in cli {
        cfg.apply_text(k, v)?;
    }
    let notes = match &p.notes {
        None => Vec::new(),
        Some(NotesSpec::Inline(n)) => n.clone(),
        Some(NotesSpec::File(f)) => load_notes(&resolve(base, f))?,
    };
    let (r, t) = (
        load_signal(&resolve(base, &p.reference))?,
        load_signal(&resolve(base, &p.test))?,
    );
    compare(&p.label, &r, &t, &notes, &cfg)
}

/// Scores every pair; `cli` overrides are applied last. Result order follows [`sort_outcomes`].
pub fn run_batch(
    m: &Manifest,
    base: &Path,
    cli: &[(String, String)],
) -> Result<Vec<Outcome>, String> {
    let mut cfg = Config::default();
    cfg.apply_json(&m.settings)?;
    let mut out: Vec<Outcome> = m
        .pairs
        .iter()
        .map(|p| match run_pair(p, base, &cfg, cli) {
            Ok(r) => Outcome::Done(Box::new(r)),
            Err(e) => Outcome::Failed(p.label.clone(), e),
        })
        .collect();
    sort_outcomes(&mut out);
    Ok(out)
}

/// Sorts worst first (descending ratio); equal ratios keep manifest order.
pub fn sort_outcomes(v: &mut [Outcome]) {
    v.sort_by(|a, b| b.ratio().total_cmp(&a.ratio()));
}

/// Fixed-width table, one row per pair, worst first.
pub fn table(v: &[Outcome]) -> String {
    let w = v
        .iter()
        .map(|o| o.label().chars().count())
        .max()
        .unwrap_or(5)
        .max(5);
    let mut s = format!(
        "{:<w$}  {:<5}  {:>7}  {:<22}  {:>6}  {:>8}  {:>8}  {:>8}\n",
        "label", "pass", "ratio", "worst check", "lag", "rms dB", "null dB", "band dB"
    );
    for o in v {
        match o {
            Outcome::Done(r) => {
                s += &format!(
                    "{:<w$}  {:<5}  {:>7.2}  {:<22}  {:>6}  {:>+8.2}  {:>8.2}  {:>8.2}\n",
                    r.label,
                    if r.verdict.pass { "PASS" } else { "FAIL" },
                    r.verdict.worst_ratio,
                    r.verdict.worst_check.chars().take(22).collect::<String>(),
                    r.alignment.lag,
                    r.level.rms_diff_db,
                    r.level.null_db,
                    r.spectrum.worst_abs_db()
                );
            }
            Outcome::Failed(l, e) => s += &format!("{l:<w$}  ERROR  {ERROR_RATIO:>7.2}  {e}\n"),
        }
    }
    s
}

/// Machine-readable summary, worst first. With `full` every scored pair carries its whole report.
pub fn summary_json(v: &[Outcome], full: bool) -> Value {
    let pairs: Vec<Value> = v
        .iter()
        .map(|o| match o {
            Outcome::Done(r) => {
                let mut m = json!({
                    "label": r.label,
                    "pass": r.verdict.pass,
                    "status": r.status.name(),
                    "worst_ratio": round3(r.verdict.worst_ratio),
                    "worst_check": r.verdict.worst_check,
                    "lag_frames": r.alignment.lag,
                    "rms_diff_db": round3(r.level.rms_diff_db),
                    "peak_diff_db": round3(r.level.peak_diff_db),
                    "null_db": round3(r.level.null_db),
                    "band_mean_abs_db": round3(r.spectrum.mean_abs_db),
                    "band_worst_abs_db": round3(r.spectrum.worst_abs_db()),
                });
                if full {
                    m["report"] = json::report(r);
                }
                m
            }
            Outcome::Failed(l, e) => {
                json!({"label": l, "pass": false, "error": e, "worst_ratio": ERROR_RATIO})
            }
        })
        .collect();
    let passed = v.iter().filter(|o| o.pass()).count();
    let errors = v
        .iter()
        .filter(|o| matches!(o, Outcome::Failed(..)))
        .count();
    json!({
        "total": v.len(),
        "passed": passed,
        "failed": v.len() - passed - errors,
        "errors": errors,
        "worst_label": v.first().map_or(Value::Null, |o| json!(o.label())),
        "pairs": pairs,
    })
}

fn round3(x: f64) -> f64 {
    super::signal::round_to(x, 3)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_compare::support::{synth, RATE};
    use crate::wav_io::write_wav;

    fn parse(s: &str) -> Result<Manifest, String> {
        parse_manifest(&serde_json::from_str(s).unwrap())
    }

    #[test]
    fn manifest_forms_and_defaults_parse() {
        let m = parse(r#"{"thresholds":{"max-lag":4},"pairs":[
            {"reference":"a.wav","test":"b.wav"},
            {"label":"x","reference":"c.wav","test":"d.wav","notes":"n.json","thresholds":{"bands":"octave"}},
            {"label":"y","reference":"e.wav","test":"f.wav","notes":[{"start_s":0,"end_s":1}]}]}"#).unwrap();
        assert_eq!(m.pairs.len(), 3);
        assert_eq!(m.pairs[0].label, "pair0");
        assert_eq!(m.pairs[1].notes, Some(NotesSpec::File("n.json".into())));
        assert!(matches!(m.pairs[2].notes, Some(NotesSpec::Inline(ref n)) if n.len() == 1));
        assert_eq!(m.settings["max-lag"], 4);
        assert_eq!(
            parse(r#"[{"reference":"a","test":"b"}]"#)
                .unwrap()
                .pairs
                .len(),
            1
        );
    }

    #[test]
    fn malformed_manifests_are_rejected_with_the_pair_index() {
        assert!(parse(r#"{"pairs":[{"test":"b"}]}"#)
            .unwrap_err()
            .contains("pair 0"));
        assert!(parse(r#"{"x":[]}"#).is_err());
        assert!(parse("3").is_err());
        assert!(parse(r#"{"pairs":3}"#).is_err());
        assert!(parse(r#"{"pairs":[]}"#).unwrap_err().contains("no pairs"));
        assert!(parse("[]").is_err());
        assert!(parse(r#"{"thresholds":3,"pairs":[]}"#).is_err());
        assert!(parse(
            r#"{"pairs":[{"reference":"a","test":"b","notes":[{"start_s":2,"end_s":1}]}]}"#
        )
        .unwrap_err()
        .contains("pair 0"));
        assert!(parse(r#"{"pairs":[{"reference":"a","test":"b","thresholds":1}]}"#).is_err());
    }

    fn write(dir: &Path, name: &str, x: &[f32]) {
        std::fs::write(dir.join(name), write_wav(&[x.to_vec()], RATE)).unwrap();
    }

    #[test]
    fn a_batch_is_scored_sorted_worst_first_and_errors_do_not_stop_it() {
        let dir =
            std::env::temp_dir().join(format!("nord_audio_compare_batch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let x = synth(8_000, 0, 0.5);
        write(&dir, "ref.wav", &x);
        write(&dir, "same.wav", &x);
        write(&dir, "quiet.wav", &synth(8_000, 0, 0.05));
        let m = parse(
            r#"{"pairs":[
            {"label":"good","reference":"ref.wav","test":"same.wav"},
            {"label":"missing","reference":"ref.wav","test":"nope.wav"},
            {"label":"quiet","reference":"ref.wav","test":"quiet.wav"}]}"#,
        )
        .unwrap();
        let out = run_batch(&m, &dir, &[]).unwrap();
        let order: Vec<&str> = out.iter().map(Outcome::label).collect();
        assert_eq!(order, ["missing", "quiet", "good"]);
        assert!(out[2].pass() && !out[1].pass() && !out[0].pass());
        let t = table(&out);
        assert!(
            t.lines().count() == 4
                && t.contains("ERROR")
                && t.contains("FAIL")
                && t.contains("PASS")
        );
        let s = summary_json(&out, false);
        assert_eq!(
            (
                s["total"].clone(),
                s["passed"].clone(),
                s["failed"].clone(),
                s["errors"].clone()
            ),
            (3.into(), 1.into(), 1.into(), 1.into())
        );
        assert_eq!(s["worst_label"], "missing");
        assert!(s["pairs"][1].get("report").is_none());
        assert!(summary_json(&out, true)["pairs"][1].get("report").is_some());
        // CLI overrides win over the manifest: a huge level limit lets the quiet pair's level pass.
        let cli = vec![("max-level-db".to_string(), "40".to_string())];
        let loose = run_batch(&m, &dir, &cli).unwrap();
        let q = loose.iter().find(|o| o.label() == "quiet").unwrap();
        if let Outcome::Done(r) = q {
            assert!(r
                .verdict
                .checks
                .iter()
                .any(|c| c.name == "rms_diff_db" && c.pass));
        } else {
            panic!("quiet pair should be scored");
        }
        // A huge search lag is clamped: the batch finishes and every pair is still scored.
        let huge = parse(r#"{"thresholds":{"search-lag":1e11},"pairs":[{"reference":"ref.wav","test":"same.wav"}]}"#).unwrap();
        assert!(run_batch(&huge, &dir, &[]).unwrap()[0].pass());
        assert!(run_batch(&m, &dir, &[("max-level-db".into(), "x".into())])
            .unwrap()
            .iter()
            .all(|o| matches!(o, Outcome::Failed(..))));
    }

    #[test]
    fn equal_ratios_keep_manifest_order_and_an_empty_outcome_list_renders() {
        let mut v = vec![
            Outcome::Failed("b".into(), "e".into()),
            Outcome::Failed("a".into(), "e".into()),
        ];
        sort_outcomes(&mut v);
        assert_eq!(v[0].label(), "b");
        assert_eq!(summary_json(&[], false)["worst_label"], Value::Null);
        assert_eq!(table(&[]).lines().count(), 1);
    }
}
