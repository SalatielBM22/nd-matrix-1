//! Firmware-parity audit sweep (`docs/research/firmware-parity-audit.md`): renders every factory
//! program of a backup with the engine defaults and, for each audited flag
//! (`nord_tools::parity_variants::VARIANTS`), with that ONE flag on, and prints one JSON line per
//! program: engine census, base metrics and the change of every variant (RMS dB, centroid Hz, six
//! band deltas, output health). `--rates 44100,96000` also renders the defaults at those host
//! rates; `--velocities 40,127` renders the defaults at those velocities. Numbers only: no audio,
//! firmware or sample content leaves the machine.
//!
//! Usage: `cargo +1.100.0 run --release -p nord-tools --bin fw_parity_sweep -- <backup.ns4b>
//! [--variants all|id,id|none] [--jobs N] [--every K] [--skip N] [--limit N] [--only S]
//! [--notes 48,55,64,72] [--velocity 100] [--rates 44100,96000] [--velocities 40,127]
//! [--entries FILE] [--base-flags "--legacy-fx-rate ..."] [--list-variants]`. `--entries` names
//! the programs (one entry per line); `--base-flags` replaces the engine default as the base render
//! (attribution runs, e.g. which default path carries a host-rate change). Release build only
//! (the FX chains recurse deeply); the tool sets its own worker stack.

use nord_core::cbin::{CbinFile, Ns4BackupArchive, ProgramDecoded, ProgramSoundRefs};
use nord_core::render::render_timeline;
use nord_core::render_opts::FirmwareOptions;
use nord_tools::parity_metrics::{deltas, measure, rms_delta_db, Metrics, BAND_NAMES};
use nord_tools::parity_variants::{Variant, VARIANTS};
use nord_tools::sweep_load::{
    build_engine_at, events, flag, load_sounds, panic_message, PianoCache, SynthCache, FS,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::File;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// Frames the chord is held at 48 kHz (2.08 s); scaled with the rate.
/// ASSUMED: the `program_rank` convention (long enough for attack, decay and the FX to settle).
const HOLD_SECONDS: f64 = 100_000.0 / 48_000.0;
/// Stack of a render worker thread. ASSUMED: 256 MB is ample; only address space is reserved.
const WORKER_STACK: usize = 256 << 20;

struct Case<'a> {
    prog: &'a ProgramDecoded,
    refs: &'a ProgramSoundRefs,
    pianos: &'a PianoCache,
    synths: &'a SynthCache,
    notes: &'a [u8],
}

impl Case<'_> {
    /// Renders with `opts` at `rate` and `velocity`; a panic is returned as text.
    fn run(&self, opts: &FirmwareOptions, rate: f32, velocity: u8) -> Result<Metrics, String> {
        catch_unwind(AssertUnwindSafe(|| {
            let mut engine =
                build_engine_at(rate, self.prog, self.refs, self.pianos, self.synths, opts);
            let hold = (HOLD_SECONDS * f64::from(rate)) as usize;
            let frames = (nord_tools::parity_metrics::ANALYSIS_SECONDS * f64::from(rate)) as usize;
            let ev = events(self.notes, velocity, hold);
            let (l, r) = render_timeline(&mut engine, &ev, frames);
            measure(&l, &r, f64::from(rate))
        }))
        .map_err(panic_message)
    }
}

fn metrics_json(m: &Metrics) -> Value {
    json!({
        "rms_db": m.rms_db, "peak_db": m.peak_db, "centroid_hz": m.centroid_hz,
        "bands_db": m.bands_db, "non_finite": m.non_finite, "over_0dbfs": m.over_0dbfs,
        "at_full_scale": m.at_full_scale,
    })
}

/// JSON of one render compared with `base`: its metrics plus the deltas when both are audible.
fn compared_json(base: &Metrics, var: &Result<Metrics, String>) -> Value {
    match var {
        Err(p) => json!({ "panic": p }),
        Ok(m) => {
            let mut v = metrics_json(m);
            if let Some(d) = deltas(base, m) {
                v["d_rms_db"] = json!(d.rms_db);
                v["d_centroid_hz"] = json!(d.centroid_hz);
                v["d_bands_db"] = json!(d.bands_db);
                v["d_max_band_db"] = json!(d.max_band_db);
            } else {
                // One side is silent: no spectral delta, but the level change is still data.
                v["d_rms_level_only_db"] = json!(rms_delta_db(base, m));
            }
            v
        }
    }
}

/// `f` over every item with up to `jobs` threads; results in item order.
fn run_parallel<T: Sync, R: Send>(items: &[T], jobs: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out: std::sync::Mutex<Vec<(usize, R)>> = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.min(items.len()).max(1) {
            std::thread::Builder::new()
                .stack_size(WORKER_STACK)
                .spawn_scoped(s, || loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let r = f(item);
                    out.lock().unwrap().push((i, r));
                })
                .expect("spawn render worker");
        }
    });
    let mut v = out.into_inner().unwrap();
    v.sort_by_key(|(i, _)| *i);
    v.into_iter().map(|(_, r)| r).collect()
}

/// Variants named by `--variants` (`all`, `none`, or a comma list of ids).
fn select_variants(arg: Option<&str>) -> Result<Vec<Variant>, String> {
    match arg.unwrap_or("all") {
        "all" => Ok(VARIANTS.to_vec()),
        "none" => Ok(Vec::new()),
        list => list
            .split(',')
            .map(|id| {
                VARIANTS
                    .iter()
                    .find(|v| v.id == id)
                    .copied()
                    .ok_or_else(|| format!("unknown variant '{id}'"))
            })
            .collect(),
    }
}

/// Comma list of numbers after `name`.
fn num_list<T: std::str::FromStr>(args: &[String], name: &str) -> Vec<T> {
    flag(args, name)
        .map(|v| v.split(',').filter_map(|x| x.trim().parse().ok()).collect())
        .unwrap_or_default()
}

/// Layer census used to group the results by engine family.
fn census(prog: &ProgramDecoded, refs: &ProgramSoundRefs) -> Value {
    let mask = |bits: u8| json!({ "organ": bits & 4 != 0, "piano": bits & 2 != 0, "synth": bits & 1 != 0 });
    let layers = [
        &prog.synth.layer_a,
        &prog.synth.layer_b,
        &prog.synth.layer_c,
    ];
    let sample = [
        refs.synth_a.is_some(),
        refs.synth_b.is_some(),
        refs.synth_c.is_some(),
    ];
    let synth_layers: Vec<String> = layers
        .iter()
        .zip(sample)
        .filter(|(l, _)| l.enabled)
        .map(|(l, s)| {
            format!(
                "{:?}/type{}{}",
                l.osc_mode,
                l.osc_type,
                if s { "/sample" } else { "" }
            )
        })
        .collect();
    let piano_layers = [prog.piano.layer_a.enabled, prog.piano.layer_b.enabled]
        .iter()
        .filter(|e| **e)
        .count();
    json!({
        "scene_1": mask(prog.global.section_enable_i),
        "scene_2": mask(prog.global.section_enable_ii),
        "organ_model": format!("{:?}", prog.organ.model),
        "piano_layers": piano_layers,
        "synth_layers": synth_layers,
    })
}

fn main() -> Result<(), String> {
    if std::env::args().any(|a| a == "--list-variants") {
        let list: Vec<Value> = VARIANTS
            .iter()
            .map(
                |v| json!({ "id": v.id, "scope": v.scope, "args": v.args, "evidence": v.evidence }),
            )
            .collect();
        println!("{}", Value::Array(list));
        return Ok(());
    }
    let args: Vec<String> = std::env::args().collect();
    let path = args
        .get(1)
        .ok_or("usage: fw_parity_sweep <backup.ns4b> [options]")?;
    let num = |name: &str, d: usize| flag(&args, name).and_then(|v| v.parse().ok()).unwrap_or(d);
    let jobs = num("--jobs", 1).max(1);
    let (every, skip, limit) = (
        num("--every", 1).max(1),
        num("--skip", 0),
        num("--limit", usize::MAX),
    );
    let velocity = num("--velocity", 100).min(127) as u8;
    let notes: Vec<u8> = {
        let n: Vec<u8> = num_list(&args, "--notes");
        if n.is_empty() {
            vec![48, 55, 64, 72]
        } else {
            n
        }
    };
    let variants = select_variants(flag(&args, "--variants").map(String::as_str))?;
    let rates: Vec<f32> = num_list(&args, "--rates");
    let velocities: Vec<u8> = num_list(&args, "--velocities");
    let only = flag(&args, "--only");
    let entries: Vec<String> = flag(&args, "--entries")
        .map(|f| std::fs::read_to_string(f).map_err(|e| e.to_string()))
        .transpose()?
        .map(|t| {
            t.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let base_args: Vec<String> = flag(&args, "--base-flags")
        .map(|v| v.split_whitespace().map(String::from).collect())
        .unwrap_or_default();
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let (mut pianos, mut synths): (PianoCache, SynthCache) = (HashMap::new(), HashMap::new());
    let names: Vec<String> = archive
        .entries_with_ext(".ns4p")
        .iter()
        .map(|e| e.name.clone())
        .filter(|n| only.is_none_or(|s| n.contains(s.as_str())))
        .filter(|n| entries.is_empty() || entries.contains(n))
        .skip(skip)
        .step_by(every)
        .take(limit)
        .collect();
    std::panic::set_hook(Box::new(|_| {}));
    let base_opts = FirmwareOptions::from_args(&base_args)?;
    for name in names {
        let bytes = archive
            .read_entry(&mut file, &name)
            .map_err(|e| e.to_string())?;
        let prog = CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .map_err(|e| format!("{name}: {e}"))?;
        let refs = archive.resolve_program_sounds(&prog);
        load_sounds(&archive, &mut file, &refs, &mut pianos, &mut synths);
        let case = Case {
            prog: &prog,
            refs: &refs,
            pianos: &pianos,
            synths: &synths,
            notes: &notes,
        };
        let mut line = json!({ "entry": name, "name": prog.name, "census": census(&prog, &refs),
            "notes": notes, "velocity": velocity, "band_names": BAND_NAMES });
        let base = case.run(&base_opts, FS, velocity);
        line["base"] = match &base {
            Ok(m) => metrics_json(m),
            Err(p) => json!({ "panic": p }),
        };
        if let Ok(base) = &base {
            let results = run_parallel(&variants, jobs, |v| match v.options_on(&base_args) {
                Ok(o) => compared_json(base, &case.run(&o, FS, velocity)),
                Err(e) => json!({ "error": e }),
            });
            line["variants"] = Value::Object(
                variants
                    .iter()
                    .zip(results)
                    .map(|(v, r)| (v.id.to_string(), r))
                    .collect(),
            );
            let by_rate = run_parallel(&rates, jobs, |r| {
                compared_json(base, &case.run(&base_opts, *r, velocity))
            });
            line["rates"] = Value::Object(
                rates
                    .iter()
                    .zip(by_rate)
                    .map(|(r, j)| (format!("{r}"), j))
                    .collect(),
            );
            let by_vel = run_parallel(&velocities, jobs, |v| {
                compared_json(base, &case.run(&base_opts, FS, *v))
            });
            line["velocities"] = Value::Object(
                velocities
                    .iter()
                    .zip(by_vel)
                    .map(|(v, j)| (v.to_string(), j))
                    .collect(),
            );
        }
        println!("{line}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_variants_handles_all_none_lists_and_unknown_ids() {
        assert_eq!(select_variants(None).unwrap().len(), VARIANTS.len());
        assert!(select_variants(Some("none")).unwrap().is_empty());
        let two = select_variants(Some("synth_stage3,fx_defaults")).unwrap();
        assert_eq!(two.len(), 2);
        assert!(select_variants(Some("nope")).is_err());
    }

    #[test]
    fn default_program_renders_finite_and_serialises_with_deltas() {
        let prog = ProgramDecoded::default();
        let refs = ProgramSoundRefs::default();
        let (p, s) = (HashMap::new(), HashMap::new());
        let case = Case {
            prog: &prog,
            refs: &refs,
            pianos: &p,
            synths: &s,
            notes: &[60],
        };
        let base = case.run(&FirmwareOptions::default(), FS, 100).unwrap();
        assert_eq!(base.non_finite, 0);
        let v = compared_json(&base, &Ok(base.clone()));
        assert!(v["rms_db"].is_number());
        assert!(v.get("d_rms_db").is_none() || v["d_rms_db"] == 0.0);
        assert_eq!(compared_json(&base, &Err("boom".into()))["panic"], "boom");
    }

    #[test]
    fn run_parallel_keeps_item_order() {
        let items: Vec<u32> = (0..20).collect();
        for jobs in [1, 3, 64] {
            assert_eq!(
                run_parallel(&items, jobs, |x| x * 2),
                (0..20).map(|x| x * 2).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn num_list_parses_and_skips_junk() {
        let a: Vec<String> = ["x", "--rates", "44100,x,96000"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(num_list::<f32>(&a, "--rates"), vec![44_100.0, 96_000.0]);
        assert!(num_list::<f32>(&a, "--none").is_empty());
    }

    #[test]
    fn census_names_the_organ_model() {
        let c = census(&ProgramDecoded::default(), &ProgramSoundRefs::default());
        assert!(c["organ_model"].is_string());
    }
}
