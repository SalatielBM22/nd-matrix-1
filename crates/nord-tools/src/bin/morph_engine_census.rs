//! Morph depths the native engine holds for every `.ns4p` program of a backup, and (with
//! `--audible`) whether each one reaches the audio under the default options.
//!
//! Usage: `cargo run --release -p nord-tools --bin morph_engine_census -- <backup.ns4b>
//! [--audible] [--only <substring>] [--frames N] [firmware flags]`. Without `--audible` the CSV is
//! `program,name,instance,wheel,at,pedal` (compare with `python tools/arm_morph_compare.py`).
//! With it, two columns follow: `source` (the deepest one) and `diff_db`, the level of
//! the difference between a render with that controller at rest and at 127 while every other depth
//! is cleared (`same` = bit identical, the depth does not reach the audio). Derived numbers only.
//! Release build only.

use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_core::engine::Stage4Engine;
use nord_core::render::render_timeline;
use nord_core::render_opts::FirmwareOptions;
use nord_tools::morph_engine_census::{csv_rows, difference_db, engine_depths, keep_only, SOURCES};
use nord_tools::sweep_flags::{apply_legacy_flags, controller_events};
use nord_tools::sweep_load::{build_engine, events, flag, load_sounds, PianoCache, SynthCache, FS};
use std::collections::HashMap;
use std::fs::File;

/// Same note set and velocity as `program_sweep`.
const NOTES: [u8; 4] = [48, 55, 64, 72];
const VELOCITY: u8 = 100;

/// The `diff_db` column: `same` for bit identical renders.
fn diff_cell(diff: Option<f64>) -> String {
    diff.map_or("same".to_string(), |d| format!("{d:.1}"))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let path = args
        .get(1)
        .ok_or("usage: morph_engine_census <backup.ns4b> [--audible] [--only S] [--frames N]")?;
    let audible = args.iter().any(|a| a == "--audible");
    let frames: usize = flag(&args, "--frames")
        .and_then(|v| v.parse().ok())
        .unwrap_or(72_000);
    let only = flag(&args, "--only");
    let mut opts = FirmwareOptions::default();
    apply_legacy_flags(&mut opts, &args);
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut pianos: PianoCache = HashMap::new();
    let mut synths: SynthCache = HashMap::new();
    let mut names: Vec<String> = archive
        .entries_with_ext(".ns4p")
        .iter()
        .map(|e| e.name.clone())
        .filter(|n| n.starts_with("Program/") && only.is_none_or(|s| n.contains(s.as_str())))
        .collect();
    names.sort();
    println!(
        "program,name,instance,wheel,at,pedal{}",
        if audible { ",source,diff_db" } else { "" }
    );
    for name in names {
        let bytes = archive
            .read_entry(&mut file, &name)
            .map_err(|e| e.to_string())?;
        let prog = CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .map_err(|e| format!("{name}: {e}"))?;
        let mut engine = Stage4Engine::new(FS);
        engine.apply_program(&prog);
        let depths = engine_depths(&engine);
        if !audible {
            print!("{}", csv_rows(&name, &depths));
            continue;
        }
        if depths.is_empty() {
            continue;
        }
        let refs = archive.resolve_program_sounds(&prog);
        // Only this program's sounds: the factory pianos together do not fit in memory.
        pianos.clear();
        synths.clear();
        load_sounds(&archive, &mut file, &refs, &mut pianos, &mut synths);
        for depth in &depths {
            let deepest = (0..3)
                .max_by(|&a, &b| depth.steps[a].abs().total_cmp(&depth.steps[b].abs()))
                .unwrap_or(0);
            let render = |value: u8| {
                let mut e = build_engine(&prog, &refs, &pianos, &synths, &opts);
                keep_only(&mut e, depth.name, depth.instance);
                let c = |i: usize| (i == deepest).then_some(value);
                let mut timeline = controller_events(c(0), c(1), c(2));
                timeline.extend(events(&NOTES, VELOCITY, frames * 2 / 3));
                let (mut l, r) = render_timeline(&mut e, &timeline, frames);
                l.extend(r);
                l
            };
            let diff = diff_cell(difference_db(&render(0), &render(127)));
            let row = csv_rows(&name, std::slice::from_ref(depth));
            println!("{},{},{diff}", row.trim_end(), SOURCES[deepest]);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_renders_print_same_and_others_one_decimal() {
        assert_eq!(diff_cell(None), "same");
        assert_eq!(diff_cell(Some(-15.34)), "-15.3");
    }
}
