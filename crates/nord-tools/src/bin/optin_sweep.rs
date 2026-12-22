//! Renders every `.ns4p` program of a backup with the engine default and with each variant of a
//! variant file (`name: flags` lines, `base:` replaces the default), one JSON line per program.
//!
//! Usage: `cargo run --release -p nord-tools --bin optin_sweep -- <backup.ns4b> <variants.txt>
//! [--skip N] [--every K] [--limit N] [--frames N]`
//!
//! Same notes, velocity and hold as `program_sweep`. No sound cache is kept between programs, so
//! memory stays at one program's sounds. Output holds derived numbers only. Release build only.

use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_core::render::render_timeline;
use nord_core::render_opts::FirmwareOptions;
use nord_core::sweep::analyze;
use nord_tools::optin_sweep::{audio_hash, parse_variants, residual_db};
use nord_tools::sweep_load::{
    build_engine, events, flag, load_sounds, panic_message, PianoCache, SynthCache,
};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::File;
use std::panic::{catch_unwind, AssertUnwindSafe};

const NOTES: [u8; 4] = [48, 55, 64, 72];
const VELOCITY: u8 = 100;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, list, ..] = args.as_slice() else {
        return Err(
            "usage: optin_sweep <backup.ns4b> <variants.txt> [--skip N] [--every K]".into(),
        );
    };
    let number = |name: &str, default: usize| {
        flag(&args, name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let frames = number("--frames", 96_000);
    let variants = parse_variants(&std::fs::read_to_string(list).map_err(|e| e.to_string())?)?;
    // A variant named `base` replaces the bare default as the baseline.
    let base_args = variants.iter().find(|v| v.name == "base").map(|v| &v.args);
    let base_options = FirmwareOptions::from_args(base_args.map_or(&[][..], Vec::as_slice))?;
    let variants: Vec<_> = variants.iter().filter(|v| v.name != "base").collect();
    let mut options = Vec::new();
    for v in &variants {
        options.push(FirmwareOptions::from_args(&v.args)?);
    }
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let names: Vec<String> = archive
        .entries_with_ext(".ns4p")
        .iter()
        .map(|e| e.name.clone())
        .skip(number("--skip", 0))
        .step_by(number("--every", 1).max(1))
        .take(number("--limit", usize::MAX))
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
        let (mut pianos, mut synths): (PianoCache, SynthCache) = (HashMap::new(), HashMap::new());
        load_sounds(&archive, &mut file, &refs, &mut pianos, &mut synths);
        let render = |opts: &FirmwareOptions| {
            catch_unwind(AssertUnwindSafe(|| {
                let mut engine = build_engine(&prog, &refs, &pianos, &synths, opts);
                render_timeline(
                    &mut engine,
                    &events(&NOTES, VELOCITY, frames * 3 / 4),
                    frames,
                )
            }))
            .map_err(panic_message)
        };
        let stats = |l: &[f32], r: &[f32]| serde_json::to_value(analyze(l, r));
        let base = render(&base_options)?;
        let mut out = serde_json::Map::new();
        for (v, opts) in variants.iter().zip(&options) {
            let value = match render(opts) {
                Ok(x) => match residual_db((&base.0, &base.1), (&x.0, &x.1)) {
                    None => continue,
                    Some(db) => {
                        let mut s = stats(&x.0, &x.1).map_err(|e| e.to_string())?;
                        s["residual_db"] = json!(db);
                        s
                    }
                },
                Err(p) => json!({ "panic": p }),
            };
            out.insert(v.name.clone(), value);
        }
        let base_stats: Value = stats(&base.0, &base.1).map_err(|e| e.to_string())?;
        println!(
            "{}",
            json!({ "entry": name, "hash": audio_hash(&base.0, &base.1), "base": base_stats,
                "changed": out })
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_set_matches_program_sweep() {
        assert_eq!((NOTES, VELOCITY), ([48, 55, 64, 72], 100));
        assert_eq!(events(&NOTES, VELOCITY, 72_000).len(), 2 * NOTES.len());
    }
}
