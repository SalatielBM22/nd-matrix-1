//! Renders every program of a backup with the default engine and with the firmware cutoff LFO law
//! (`FirmwareOptions::synth_fw_lfo_law`, D326) and prints one JSON line per program with the output
//! health (peak, RMS, NaN / Inf, clipped samples, silence) and spectral centroid of both renders.
//!
//! Usage: `lfo_law_sweep <backup.ns4b> [--frames N] [--only S] [--notes a,b] [--velocity V]
//! [--flag <ns4 render flag>]` (`--flag` is applied to the second render only, default
//! `--synth-fw-lfo-law`). Derived numbers only. Release build only.

use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_core::render::render_timeline;
use nord_core::render_opts::FirmwareOptions;
use nord_core::sweep::analyze;
use nord_tools::spectral::centroid_hz;
use nord_tools::sweep_load::{build_engine, events, flag, load_sounds, PianoCache, SynthCache, FS};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::File;

/// Notes of the sweep: C3, G3, E4, C5.
const NOTES: [u8; 4] = [48, 55, 64, 72];

/// Health and brightness of one render as JSON.
fn stats_json(l: &[f32], r: &[f32]) -> Value {
    let s = analyze(l, r);
    let mono: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (a + b)).collect();
    json!({ "peak": s.peak, "rms": s.rms, "nan": s.nan, "inf": s.inf, "clipped": s.clipped,
            "silent": s.silent, "centroid": centroid_hz(&mono, FS) })
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).ok_or("usage: lfo_law_sweep <backup.ns4b>")?;
    let frames: usize = flag(&args, "--frames")
        .and_then(|v| v.parse().ok())
        .unwrap_or(192_000);
    let only = flag(&args, "--only");
    let velocity: u8 = flag(&args, "--velocity")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let notes: Vec<u8> = flag(&args, "--notes").map_or_else(
        || NOTES.to_vec(),
        |v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect(),
    );
    let extra = flag(&args, "--flag")
        .cloned()
        .unwrap_or("--synth-fw-lfo-law".into());
    let variant = FirmwareOptions::from_args(&[extra]).map_err(|e| e.to_string())?;
    let base = FirmwareOptions::default();
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let (mut pianos, mut synths): (PianoCache, SynthCache) = (HashMap::new(), HashMap::new());
    let names: Vec<String> = archive
        .entries_with_ext(".ns4p")
        .iter()
        .map(|e| e.name.clone())
        .filter(|n| only.is_none_or(|s| n.contains(s.as_str())))
        .collect();
    std::panic::set_hook(Box::new(|_| {}));
    for name in names {
        let bytes = archive
            .read_entry(&mut file, &name)
            .map_err(|e| e.to_string())?;
        let prog = CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .map_err(|e| format!("{name}: {e}"))?;
        let refs = archive.resolve_program_sounds(&prog);
        load_sounds(&archive, &mut file, &refs, &mut pianos, &mut synths);
        let mut out = serde_json::Map::new();
        for (label, opts) in [("default", &base), ("variant", &variant)] {
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut e = build_engine(&prog, &refs, &pianos, &synths, opts);
                let (l, r) =
                    render_timeline(&mut e, &events(&notes, velocity, frames * 3 / 4), frames);
                stats_json(&l, &r)
            }));
            out.insert(
                label.into(),
                run.unwrap_or_else(|_| json!({ "panic": true })),
            );
        }
        println!("{}", json!({ "entry": name, "renders": out }));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_json_reports_health_and_centroid() {
        let x: Vec<f32> = (0..4800)
            .map(|i| (2.0 * std::f32::consts::PI * 1000.0 * i as f32 / FS).sin() * 0.5)
            .collect();
        let v = stats_json(&x, &x);
        assert_eq!(v["nan"], 0);
        assert_eq!(v["silent"], false);
        assert!((v["peak"].as_f64().unwrap() - 0.5).abs() < 0.01);
        assert!(v["centroid"].as_f64().unwrap() > 800.0);
    }
}
