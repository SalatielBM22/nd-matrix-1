//! The logic of the `lle_golden` binary (`nord-tools`), here so it is tested.
//!
//! ```text
//! lle_golden (--dir DIR | --synthetic) [--scenario NAME]... [--ticks N] [--threads N]
//!            [--pins FILE] (--check | --write | --matrix)
//!   --check   (default) run the baseline engine, demand finite output and equality with the pins
//!   --write   run the baseline engine and (re)write the pins of the scenarios named; with
//!             `--synthetic` it needs `--pins FILE` (never the default file of the real pins)
//!   --wav DIR with --check or --write: also write the host buffer of each scenario run to
//!             `DIR/<scenario>_<ticks>.wav` and every chip that sounded to
//!             `DIR/<scenario>_<ticks>_<chip>.wav` (32-bit float stereo at the DSP frame rate,
//!             rounded to 43,402 Hz in the header; the exact rate is 43,402.34375 Hz)
//!   --matrix  run every tier and bus combination and demand identical digests (no pins needed)
//!   --sharc-tier interp|uop|uop-native|uop-checked  with --check or --write: the SHARC tier of the
//!             run (default interp). The pins are the interpreter's, so a tier that differs fails
//!             the check; `uop-checked` also replays every pass on the interpreter and panics at
//!             the first pass that differs (an exactness run: it allocates, it is slow)
//!   --times   with --check or --write: per node, the mean and median wall time of its passes
//! ```
//! Exit status: `Ok(true)` all good, `Ok(false)` a check failed (text says which), `Err` usage.

use super::fw::{dir_from_env, FirmwareWorld};
use super::matrix::run_matrix;
use super::pin::{default_path, diff, key, Pins};
use super::run::run_engine;
use super::scenario::{find, Scenario, SCENARIOS};
use super::synth::SynthWorld;
use super::wav::{write_chip_posts, write_chip_wav, write_host_wav};
use super::world::World;
use crate::tiers::{EngineTiers, SharcTier};
use std::fmt::Write as _;
use std::path::PathBuf;

/// Default run length: ARM ticks (24,000 = 1 s of virtual time), the length of the real-boot
/// tier test. ASSUMED: long enough for the boot to reach the first notes' messages; unverified
/// without firmware.
pub const DEFAULT_TICKS: u64 = 400;
/// Default highest thread count of the `ThreadedBus` rows.
pub const DEFAULT_THREADS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Check,
    Write,
    Matrix,
}

struct Args {
    dir: Option<PathBuf>,
    synthetic: bool,
    scenarios: Vec<&'static Scenario>,
    ticks: u64,
    threads: usize,
    pins: PathBuf,
    /// `--notes a,b,c`: replaces the note script of every scenario run.
    notes: Option<Vec<u8>>,
    /// `--velocity V`: note-on velocity of every scenario run (1 to 127; default: the scenario's 100).
    velocity: Option<u8>,
    /// `--sustain`: CC 64 down before the notes and up after them (opt-in; the pins have none).
    sustain: bool,
    /// Directory for the host WAVs (`--wav`).
    wav: Option<PathBuf>,
    /// `--pins` was given.
    pins_given: bool,
    /// `--sharc-tier NAME` (`interp`, `uop`, `uop-native`, `uop-checked`): the SHARC tier of the
    /// `--check` and `--write` runs. The pins are those of the interpreter, so a tier that
    /// differs shows as a mismatch; `uop-checked` also panics at the first pass that differs.
    sharc: SharcTier,
    /// `--times`: one line per node with the wall time of its passes in this run (timings are
    /// not deterministic; read ratios of two runs on a quiet machine, never absolutes).
    times: bool,
    mode: Mode,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        dir: None,
        synthetic: false,
        scenarios: Vec::new(),
        ticks: DEFAULT_TICKS,
        threads: DEFAULT_THREADS,
        pins: default_path(),
        pins_given: false,
        sharc: SharcTier::Interp,
        times: false,
        wav: None,
        notes: None,
        velocity: None,
        sustain: false,
        mode: Mode::Check,
    };
    let mut it = args.iter();
    while let Some(k) = it.next() {
        let mut val = || it.next().cloned().ok_or(format!("{k} needs a value"));
        match k.as_str() {
            "--dir" => a.dir = Some(val()?.into()),
            "--synthetic" => a.synthetic = true,
            "--scenario" => {
                let n = val()?;
                a.scenarios
                    .push(find(&n).ok_or(format!("unknown scenario {n:?}"))?);
            }
            "--ticks" => a.ticks = val()?.parse().map_err(|e| format!("--ticks: {e}"))?,
            "--threads" => a.threads = val()?.parse().map_err(|e| format!("--threads: {e}"))?,
            "--pins" => {
                a.pins = val()?.into();
                a.pins_given = true;
            }
            "--notes" => {
                let n: Result<Vec<u8>, _> = val()?.split(',').map(|t| t.trim().parse()).collect();
                a.notes = Some(n.map_err(|e| format!("--notes: {e}"))?);
            }
            "--velocity" => {
                let v: u8 = val()?.parse().map_err(|e| format!("--velocity: {e}"))?;
                if !(1..=127).contains(&v) {
                    return Err("--velocity: want 1 to 127".into());
                }
                a.velocity = Some(v);
            }
            "--sustain" => a.sustain = true,
            "--sharc-tier" => a.sharc = val()?.parse()?,
            "--times" => a.times = true,
            "--wav" => a.wav = Some(val()?.into()),
            "--check" => a.mode = Mode::Check,
            "--write" => a.mode = Mode::Write,
            "--matrix" => a.mode = Mode::Matrix,
            "--legacy-unpaced" => nord_sharc::runner::live_sy::set_legacy_unpaced(true),
            _ => return Err(format!("unknown argument {k:?}")),
        }
    }
    if a.dir.is_none() && !a.synthetic {
        a.dir = dir_from_env();
    }
    if a.dir.is_none() && !a.synthetic {
        return Err("usage: lle_golden (--dir DIR | --synthetic) [--scenario NAME]... [--ticks N] [--threads N] [--pins FILE] [--wav DIR] [--notes N,N] [--velocity V] [--sharc-tier T] [--times] [--sustain] [--legacy-unpaced] [--check | --write | --matrix]".into());
    }
    if a.synthetic && a.mode != Mode::Matrix && (!a.pins_given || a.pins == default_path()) {
        // the synthetic world writes `name@ticks` keys like the firmware: on the default pin file
        // it would replace or be compared with the real pins
        return Err(format!("--synthetic with --write or --check needs --pins FILE other than {} (the default file holds the firmware pins)", default_path().display()));
    }
    if a.ticks == 0 || a.threads == 0 {
        return Err("--ticks and --threads must be at least 1".into());
    }
    if a.scenarios.is_empty() {
        a.scenarios = SCENARIOS.iter().collect();
    }
    Ok(a)
}

/// Prints the pending line of `sc` and returns `true` when the scenario cannot run yet.
fn announce_pending(sc: &Scenario, out: &mut String) -> bool {
    let Some(why) = sc.pending else {
        return false;
    };
    let _ = writeln!(out, "{}: PENDING, not run ({why})", sc.name);
    true
}

/// Runs the tool; `out` receives what it prints.
/// Posts after this DSP pass count as "after the boot log" in the per-chip message line.
const LATE_PASS: u64 = 2;

pub fn run(args: &[String], out: &mut String) -> Result<bool, String> {
    let a = parse(args)?;
    let world: Box<dyn World> = match &a.dir {
        Some(d) if !a.synthetic => Box::new(FirmwareWorld::open(d)?),
        _ => Box::new(SynthWorld),
    };
    let _ = writeln!(out, "world: {}", world.label());
    // the matrix needs no pins: a damaged pin file must not stop it
    let mut pins = if a.mode == Mode::Matrix {
        Pins::default()
    } else {
        Pins::load(&a.pins)?.unwrap_or_default()
    };
    let mut ok = true;
    let mut wrote = false;
    for base in &a.scenarios {
        let mut owned = a.notes.as_deref().map(|n| base.with_notes(n));
        if let Some(v) = a.velocity {
            owned = Some(owned.as_ref().unwrap_or(base).with_velocity(v));
        }
        if a.sustain {
            owned = Some(owned.as_ref().unwrap_or(base).with_sustain());
        }
        let sc = owned.as_ref().unwrap_or(base);
        if announce_pending(sc, out) {
            continue;
        }
        if a.mode == Mode::Matrix {
            let rep = run_matrix(world.as_ref(), sc, a.ticks, a.threads);
            ok &= rep.ok();
            out.push_str(&rep.render());
            continue;
        }
        let tiers = EngineTiers {
            sharc: a.sharc,
            ..EngineTiers::BASELINE
        };
        let o = run_engine(world.as_ref(), sc, a.ticks, tiers)?;
        if let Some(dir) = &a.wav {
            let f = write_host_wav(dir, sc.name, a.ticks, &o.host)?;
            let _ = writeln!(out, "{}@{} host wav: {}", sc.name, a.ticks, f.display());
            // chips that sounded: the stage between lane and host is visible in these files
            for ((n, fr), posts) in o.names.iter().zip(&o.frames).zip(&o.posts) {
                if o.pin.streams.get(n).is_some_and(|d| !d.silent()) {
                    let f = write_chip_wav(dir, sc.name, a.ticks, n, fr)?;
                    let _ = writeln!(out, "{}@{} {n} wav: {}", sc.name, a.ticks, f.display());
                }
                // a silent chip still lists what the ARM sent it (why it is silent)
                if !posts.is_empty() {
                    let f = write_chip_posts(dir, sc.name, a.ticks, n, posts)?;
                    let _ = writeln!(out, "{}@{} {n} posts: {}", sc.name, a.ticks, f.display());
                }
            }
        }
        if a.sharc != SharcTier::Interp {
            for r in &o.node_runs {
                let _ = writeln!(
                    out,
                    "{}@{} {:<5} ran on {}: {} uop steps, {} single steps",
                    sc.name,
                    a.ticks,
                    r.name,
                    r.tier.name(),
                    r.uop_steps,
                    r.single_steps
                );
            }
        }
        if a.times {
            for r in &o.node_runs {
                let _ = writeln!(
                    out,
                    "{}@{} {:<5} {} passes: mean {:.1} us, p50 {:.1} us (wall, this run)",
                    sc.name,
                    a.ticks,
                    r.name,
                    r.passes,
                    r.mean_ns as f64 / 1e3,
                    r.p50_ns as f64 / 1e3
                );
            }
        }
        let bad: Vec<_> = o.pin.streams.iter().filter(|(_, d)| !d.finite()).collect();
        for (n, d) in o.pin.streams.iter() {
            let kind = if d.silent() { "silent" } else { "driven" };
            let _ = writeln!(out, "{}@{} {n:<5} {kind} {}", sc.name, a.ticks, d.text());
        }
        for (n, posts) in o.names.iter().zip(&o.posts) {
            let late = posts.iter().filter(|p| p.pass > LATE_PASS).count();
            let last = posts.last().map_or(0, |p| p.pass);
            let _ = writeln!(
                out,
                "{}@{} {n:<5} posts={} after-pass-{LATE_PASS}={late} last-pass={last}",
                sc.name,
                a.ticks,
                posts.len()
            );
        }
        if !bad.is_empty() {
            let names: Vec<_> = bad.iter().map(|b| b.0.as_str()).collect();
            let _ = writeln!(out, "{}: NON-FINITE output in {names:?}", sc.name);
            ok = false;
            continue;
        }
        let k = key(sc.name, a.ticks);
        if a.mode == Mode::Write {
            pins.0.insert(k, o.pin);
            wrote = true;
        } else {
            match pins.0.get(&k) {
                None => {
                    let _ = writeln!(out, "{k}: no pin in {}; run with --write", a.pins.display());
                    ok = false;
                }
                Some(want) => {
                    let d = diff(want, &o.pin);
                    ok &= d.is_empty();
                    let _ = writeln!(
                        out,
                        "{k}: {}",
                        if d.is_empty() {
                            "matches the pin".into()
                        } else {
                            format!("MISMATCH\n  {}", d.join("\n  "))
                        }
                    );
                }
            }
        }
    }
    if wrote && ok {
        let header = "nord-lle golden digests: derived data, git-ignored, never committed.\nRegenerate: cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --write\nA speed tier never changes a digest: see docs/research/golden-audio.md.";
        pins.save(&a.pins, header)?;
        let _ = writeln!(out, "wrote {}", a.pins.display());
    }
    Ok(ok)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(args: &[&str]) -> (Result<bool, String>, String) {
        let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let mut out = String::new();
        (run(&a, &mut out), out)
    }

    fn tmp(name: &str) -> String {
        std::env::temp_dir()
            .join(format!("nord_lle_cli_{}_{name}", std::process::id()))
            .display()
            .to_string()
    }

    #[test]
    fn a_sharc_tier_runs_against_the_interpreters_pins() {
        let pins = tmp("tier_pins.txt");
        let base = [
            "--synthetic",
            "--pins",
            &pins,
            "--scenario",
            "pno-key",
            "--ticks",
            "120",
        ];
        let with = |m: &[&'static str]| [&base[..], m].concat();
        let (r, out) = go(&with(&["--write"]));
        assert_eq!(r, Ok(true), "{out}");
        for tier in ["uop", "uop-checked"] {
            let (r, out) = go(&with(&["--check", "--sharc-tier", tier]));
            assert_eq!(r, Ok(true), "{tier}: {out}");
            assert!(out.contains("matches the pin"), "{tier}: {out}");
        }
        let (r, _) = go(&with(&["--check", "--sharc-tier", "bogus"]));
        assert!(r.unwrap_err().contains("unknown SHARC tier"));
        let _ = std::fs::remove_file(&pins);
    }

    #[test]
    fn write_then_check_then_a_changed_run_length_has_no_pin() {
        let pins = tmp("pins.txt");
        let base = [
            "--synthetic",
            "--pins",
            &pins,
            "--scenario",
            "pno-key",
            "--ticks",
            "120",
        ];
        let with = |m: &'static str| [&base[..], &[m]].concat();
        let (r, out) = go(&with("--check"));
        assert_eq!(r, Ok(false), "{out}");
        assert!(out.contains("no pin"), "{out}");
        let (r, out) = go(&with("--write"));
        assert_eq!(r, Ok(true), "{out}");
        assert!(
            out.contains("driven"),
            "the key drives the synthetic chips: {out}"
        );
        let (r, out) = go(&with("--check"));
        assert_eq!(r, Ok(true), "{out}");
        assert!(out.contains("matches the pin"));
        let (r, out) = go(&[
            "--synthetic",
            "--pins",
            &pins,
            "--scenario",
            "pno-key",
            "--ticks",
            "121",
        ]);
        assert_eq!(r, Ok(false), "{out}");
        // a pin that differs is reported, not accepted
        let text = std::fs::read_to_string(&pins)
            .unwrap()
            .replacen("frames=", "frames=9", 1);
        std::fs::write(&pins, text).unwrap();
        let (r, out) = go(&with("--check"));
        let _ = std::fs::remove_file(&pins);
        assert_eq!(r, Ok(false), "{out}");
        assert!(out.contains("MISMATCH"), "{out}");
    }

    #[test]
    fn wav_writes_the_host_buffer_as_float_stereo() {
        let dir = std::env::temp_dir().join(format!("nord_lle_wav_{}", std::process::id()));
        let pins = tmp("wavpins.txt");
        let d = dir.display().to_string();
        let (r, out) = go(&[
            "--synthetic",
            "--pins",
            &pins,
            "--scenario",
            "pno-key",
            "--ticks",
            "120",
            "--write",
            "--wav",
            &d,
        ]);
        let _ = std::fs::remove_file(&pins);
        assert_eq!(r, Ok(true), "{out}");
        assert!(out.contains("host wav:"), "{out}");
        let b = std::fs::read(dir.join("pno-key_120.wav")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(&b[..4], b"RIFF");
        assert_eq!(u16::from_le_bytes([b[20], b[21]]), 3, "float format");
        assert_eq!(u16::from_le_bytes([b[22], b[23]]), 2, "stereo");
        assert_eq!(
            u32::from_le_bytes([b[24], b[25], b[26], b[27]]),
            super::super::wav::WAV_RATE
        );
        assert!(b.len() > 44, "frames were written");
    }

    #[test]
    fn synthetic_write_refuses_the_default_pin_file_and_leaves_it_alone() {
        let default = default_path();
        let before = std::fs::read(&default).ok();
        for args in [
            &["--synthetic", "--write"][..],
            &[
                "--synthetic",
                "--write",
                "--pins",
                default.to_str().unwrap(),
            ],
        ] {
            let (r, out) = go(args);
            let err = r.unwrap_err();
            assert!(err.contains("needs --pins FILE other than"), "{err}");
            assert!(out.is_empty(), "nothing ran: {out}");
        }
        assert_eq!(
            std::fs::read(&default).ok(),
            before,
            "the real pins are untouched"
        );
        // an explicit other file is fine
        let other = tmp("other_pins.txt");
        let args = ["--synthetic", "--write", "--pins", &other];
        let (r, _) = go(&[&args[..], &["--scenario", "idle", "--ticks", "30"]].concat());
        let _ = std::fs::remove_file(&other);
        assert_eq!(r, Ok(true));
    }

    #[test]
    fn every_chip_gets_a_message_count_line_after_its_digest() {
        let (r, out) = go(&[
            "--synthetic",
            "--scenario",
            "sy-key",
            "--ticks",
            "60",
            "--pins",
            &tmp("none2.txt"),
        ]);
        assert_eq!(r, Ok(false), "no pin, so the run is not ok: {out}");
        let line = out
            .lines()
            .find(|l| l.contains(" posts="))
            .unwrap_or_else(|| panic!("{out}"));
        assert!(line.starts_with("sy-key@60 "), "{line}");
        assert!(
            line.contains("after-pass-2=") && line.contains("last-pass="),
            "{line}"
        );
    }

    #[test]
    fn the_matrix_runs_every_runnable_scenario_and_lists_the_pending_ones() {
        let (r, out) = go(&[
            "--synthetic",
            "--matrix",
            "--ticks",
            "100",
            "--threads",
            "3",
            "--pins",
            &tmp("none.txt"),
        ]);
        assert_eq!(r, Ok(true), "{out}");
        for want in [
            "idle @ 100",
            "pno-key @ 100",
            "org-key @ 100",
            "fx-chain @ 100",
            "sy-key @ 100",
            "smp-key @ 100",
            "replay bus=threaded threads=3",
        ] {
            assert!(out.contains(want), "{want}\n{out}");
        }
        assert!(
            !out.contains("PENDING"),
            "every scenario runs now
{out}"
        );
    }

    #[test]
    fn velocity_is_an_opt_in_flag_in_1_to_127() {
        let to = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            parse(&to(&["--synthetic", "--matrix"])).unwrap().velocity,
            None
        );
        let a = parse(&to(&["--synthetic", "--matrix", "--velocity", "64"])).unwrap();
        assert_eq!(a.velocity, Some(64));
        for bad in ["0", "128", "x"] {
            assert!(
                parse(&to(&["--synthetic", "--velocity", bad])).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn sustain_is_an_opt_in_flag_that_reaches_the_event_script() {
        let to = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(!parse(&to(&["--synthetic", "--matrix"])).unwrap().sustain);
        let a = parse(&to(&["--synthetic", "--matrix", "--sustain"])).unwrap();
        assert!(a.sustain);
        // the matrix (no pins) runs the pedal script through every replay row
        let (r, out) = go(&[
            "--synthetic",
            "--matrix",
            "--sustain",
            "--scenario",
            "pno-key",
            "--ticks",
            "100",
            "--threads",
            "2",
        ]);
        assert_eq!(r, Ok(true), "{out}");
    }

    #[test]
    fn a_pending_scenario_is_listed_and_not_run() {
        let mut s = *find("idle").unwrap();
        let mut out = String::new();
        assert!(!announce_pending(&s, &mut out) && out.is_empty());
        s.pending = Some("waits for X");
        assert!(announce_pending(&s, &mut out));
        assert_eq!(
            out,
            "idle: PENDING, not run (waits for X)
"
        );
    }

    #[test]
    fn usage_errors_are_errors() {
        for bad in [
            &["--bogus"][..],
            &["--synthetic", "--ticks", "0"],
            &["--synthetic", "--scenario", "nope"],
            &["--synthetic", "--ticks"],
            &["--synthetic", "--threads", "x"],
            &["--synthetic", "--write"],
            &["--synthetic", "--check"],
        ] {
            assert!(go(bad).0.is_err(), "{bad:?}");
        }
        if std::env::var_os("NS4_LLE_DIR").is_none() {
            assert!(go(&[]).0.unwrap_err().starts_with("usage"));
        }
        assert!(go(&["--dir", "/definitely/not/here", "--ticks", "5"])
            .0
            .is_err());
    }
}
