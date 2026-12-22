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
use super::pin::{default_path, diff, key_with_velocity, Pins};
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
    /// `--sustain`: CC 64 down before the notes and up after them (opt-in; the pins have none).
    sustain: bool,
    /// `--velocity V`: replaces the note-on velocity (1..=127; default 100). Pair a non-default
    /// velocity with `--pins FILE` so `--write` does not overwrite the default pin.
    velocity: Option<u8>,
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
        sustain: false,
        velocity: None,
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
            "--sustain" => a.sustain = true,
            "--velocity" => {
                let v: u8 = val()?.parse().map_err(|e| format!("--velocity: {e}"))?;
                if !(1..=127).contains(&v) {
                    return Err("--velocity must be in 1..=127".into());
                }
                a.velocity = Some(v);
            }
            "--sharc-tier" => a.sharc = val()?.parse()?,
            "--times" => a.times = true,
            "--wav" => a.wav = Some(val()?.into()),
            "--check" => a.mode = Mode::Check,
            "--write" => a.mode = Mode::Write,
            "--matrix" => a.mode = Mode::Matrix,
            "--legacy-unpaced" => nord_sharc::runner::live_sy::set_legacy_unpaced(true),
            "--legacy-sy-two-isrs" => nord_sharc::runner::sy_rate::set_legacy_sy_two_isrs(true),
            _ => return Err(format!("unknown argument {k:?}")),
        }
    }
    if a.dir.is_none() && !a.synthetic {
        a.dir = dir_from_env();
    }
    if a.dir.is_none() && !a.synthetic {
        return Err("usage: lle_golden (--dir DIR | --synthetic) [--scenario NAME]... [--ticks N] [--threads N] [--pins FILE] [--wav DIR] [--notes N,N] [--velocity V] [--sharc-tier T] [--times] [--sustain] [--legacy-unpaced] [--legacy-sy-two-isrs] [--check | --write | --matrix]".into());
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
    run_with(args, out, super::keys_inject::is_set())
}

/// [`run`] with "is `NS4_LLE_KEYS` set" given (the environment is read only by `run`).
fn run_with(args: &[String], out: &mut String, keys_set: bool) -> Result<bool, String> {
    let a = parse(args)?;
    if a.mode == Mode::Write && keys_set {
        return Err("NS4_LLE_KEYS is set: --write would pin a non-default key script; use --check (it prints the digests) or unset it".into());
    }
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
        if a.sustain {
            owned = Some(owned.as_ref().unwrap_or(base).with_sustain());
        }
        if let Some(v) = a.velocity {
            owned = Some(owned.as_ref().unwrap_or(base).with_velocity(v));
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
        let k = key_with_velocity(sc.name, a.ticks, sc.velocity);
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
mod tests;

#[cfg(test)]
mod mod_tests {
    use super::*;

    #[test]
    fn parse_defaults_velocity_to_none_and_accepts_bounds() {
        let p = parse(&["--synthetic".into(), "--matrix".into()]).unwrap();
        assert_eq!(p.velocity, None);
        for v in ["1", "100", "127"] {
            let p = parse(&[
                "--synthetic".into(),
                "--matrix".into(),
                "--velocity".into(),
                v.into(),
            ])
            .unwrap();
            assert_eq!(p.velocity, Some(v.parse().unwrap()));
        }
    }
}
