//! Command-line parsing and the run loop of the `audio_compare` binary.

use super::batch::{parse_manifest, run_batch, summary_json, table, Outcome};
use super::compare::compare;
use super::config::{Config, NUMERIC_KEYS};
use super::files::{load_notes, load_signal};
use super::{json, text};
use std::path::{Path, PathBuf};

/// Usage text.
pub const USAGE: &str =
    "usage: audio_compare <reference.wav> <test.wav> [--notes notes.json] [options]
       audio_compare --batch manifest.json [options]
options: --json (JSON only on stdout)  --json-out FILE  --full (batch: embed reports)
         --bands octave|third  --<setting> <number> (see docs/specs/audio-compare.md s5)
exit: 0 all pass, 1 any fail or error, 2 usage or I/O error";

/// What to run.
#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    /// One pair, optional note file.
    Single(PathBuf, PathBuf, Option<PathBuf>),
    /// A manifest.
    Batch(PathBuf),
}

/// Parsed command line.
#[derive(Debug, Clone, PartialEq)]
pub struct Args {
    /// Single pair or batch.
    pub mode: Mode,
    /// JSON only on stdout.
    pub json: bool,
    /// Also write the JSON here.
    pub json_out: Option<PathBuf>,
    /// Embed full reports in the batch summary.
    pub full: bool,
    /// `(setting, value)` overrides in command-line order.
    pub settings: Vec<(String, String)>,
}

/// Parses the arguments after the program name.
pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let (mut pos, mut notes, mut batch) = (Vec::new(), None, None);
    let (mut json, mut json_out, mut full, mut settings) = (false, None, false, Vec::new());
    let mut it = args.iter();
    let value = |flag: &str, it: &mut std::slice::Iter<String>| {
        it.next().cloned().ok_or(format!("{flag} needs a value"))
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--full" => full = true,
            "--notes" => notes = Some(PathBuf::from(value(a, &mut it)?)),
            "--batch" => batch = Some(PathBuf::from(value(a, &mut it)?)),
            "--json-out" => json_out = Some(PathBuf::from(value(a, &mut it)?)),
            "--bands" => settings.push(("bands".to_string(), value(a, &mut it)?)),
            f if f.starts_with("--") && NUMERIC_KEYS.contains(&&f[2..]) => {
                settings.push((f[2..].to_string(), value(a, &mut it)?));
            }
            f if f.starts_with("--") => return Err(format!("unknown option {f}")),
            _ => pos.push(PathBuf::from(a)),
        }
    }
    let mode = match (batch, pos.len()) {
        (Some(_), n) if n > 0 || notes.is_some() => {
            return Err("--batch takes no positional files or --notes".into())
        }
        (Some(m), _) => Mode::Batch(m),
        (None, 2) => Mode::Single(pos.remove(0), pos.remove(0), notes),
        _ => return Err("expected <reference.wav> <test.wav> or --batch manifest.json".into()),
    };
    Ok(Args {
        mode,
        json,
        json_out,
        full,
        settings,
    })
}

fn write_json(args: &Args, v: &serde_json::Value) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    if let Some(p) = &args.json_out {
        std::fs::write(p, format!("{pretty}\n")).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    if args.json {
        println!("{pretty}");
    }
    Ok(())
}

/// Runs the command; returns the process exit code (0 pass, 1 fail, 2 error is the caller's).
pub fn run(args: &Args) -> Result<i32, String> {
    match &args.mode {
        Mode::Single(r, t, n) => {
            let mut cfg = Config::default();
            for (k, v) in &args.settings {
                cfg.apply_text(k, v)?;
            }
            let notes = n
                .as_deref()
                .map(load_notes)
                .transpose()?
                .unwrap_or_default();
            let label = t
                .file_name()
                .map_or_else(|| "test".to_string(), |s| s.to_string_lossy().into_owned());
            let rep = compare(&label, &load_signal(r)?, &load_signal(t)?, &notes, &cfg)?;
            let doc = json::report(&rep);
            if !args.json {
                print!("{}", text::report(&rep));
            }
            write_json(args, &doc)?;
            Ok(i32::from(!rep.verdict.pass))
        }
        Mode::Batch(m) => {
            let raw = std::fs::read_to_string(m).map_err(|e| format!("{}: {e}", m.display()))?;
            let manifest = parse_manifest(
                &serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", m.display()))?,
            )?;
            let base = m.parent().unwrap_or_else(|| Path::new("."));
            let out = run_batch(&manifest, base, &args.settings)?;
            let summary = summary_json(&out, args.full);
            if !args.json {
                print!("{}", table(&out));
                println!(
                    "SUMMARY_JSON {}",
                    serde_json::to_string(&summary_json(&out, false)).map_err(|e| e.to_string())?
                );
            }
            write_json(args, &summary)?;
            Ok(i32::from(!out.iter().all(Outcome::pass)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_compare::support::{synth, RATE};
    use crate::wav_io::write_wav;

    fn a(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn single_and_batch_command_lines_parse() {
        let p = parse_args(&a(
            "r.wav t.wav --notes n.json --max-lag 4 --bands octave --json",
        ))
        .unwrap();
        assert_eq!(
            p.mode,
            Mode::Single("r.wav".into(), "t.wav".into(), Some("n.json".into()))
        );
        assert!(p.json);
        assert_eq!(
            p.settings,
            [
                ("max-lag".to_string(), "4".to_string()),
                ("bands".to_string(), "octave".to_string())
            ]
        );
        let b = parse_args(&a("--batch m.json --full --json-out o.json")).unwrap();
        assert_eq!(b.mode, Mode::Batch("m.json".into()));
        assert!(b.full && b.json_out == Some("o.json".into()));
    }

    #[test]
    fn bad_command_lines_are_rejected() {
        for bad in [
            "r.wav",
            "r.wav t.wav x.wav",
            "--batch",
            "--batch m r.wav",
            "r.wav t.wav --nope 1",
            "r.wav t.wav --max-lag",
            "--batch m --notes n",
        ] {
            assert!(parse_args(&a(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn running_a_single_pair_returns_the_verdict_as_exit_code_and_writes_json() {
        let dir =
            std::env::temp_dir().join(format!("nord_audio_compare_cli_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let w = |n: &str, g: f64| {
            std::fs::write(dir.join(n), write_wav(&[synth(8_000, 0, g)], RATE)).unwrap()
        };
        w("r.wav", 0.5);
        w("same.wav", 0.5);
        w("low.wav", 0.05);
        let out = dir.join("o.json");
        let args = |t: &str| Args {
            mode: Mode::Single(dir.join("r.wav"), dir.join(t), None),
            json: false,
            json_out: Some(out.clone()),
            full: false,
            settings: vec![],
        };
        assert_eq!(run(&args("same.wav")).unwrap(), 0);
        let v: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!(v["verdict"]["pass"], true);
        assert_eq!(run(&args("low.wav")).unwrap(), 1);
        let mut bad = args("same.wav");
        bad.settings = vec![("max-lag".into(), "x".into())];
        assert!(run(&bad).is_err());
        let man = dir.join("m.json");
        std::fs::write(
            &man,
            r#"[{"label":"a","reference":"r.wav","test":"same.wav"}]"#,
        )
        .unwrap();
        let b = Args {
            mode: Mode::Batch(man),
            json: false,
            json_out: None,
            full: false,
            settings: vec![],
        };
        assert_eq!(run(&b).unwrap(), 0);
    }
}
