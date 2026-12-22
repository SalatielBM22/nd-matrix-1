//! Native side of the full-sound census against the LLE: renders factory programs with the
//! default engine on the LLE's time axis and writes, per program, the `.ns4p`, the wet and dry
//! WAVs, the sounds the oracle has to bind and one JSON line in `index.jsonl`.
//!
//! Usage: `cargo run --release -p nord-tools --bin lle_census_native -- <backup.ns4b> <out dir>
//! --event TICK:on:NOTE:VEL ... --ticks N [--only-file FILE] [--jobs N] [--no-dry] [--tag T]
//! [--firmware-... option flags of the engine]`
//!
//! `tools/lle_full_census.py` drives it. The output holds vendor-derived audio and programs: keep
//! it out of the repository (D20, D128).

use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_core::render::{render_timeline, TimedEvent};
use nord_core::render_opts::FirmwareOptions;
use nord_tools::full_census::{
    dry_program_bytes, engines, frame_of_tick, fx_summary, make_dry, mute_piano,
    oracle_reverb_type, oracle_sounds, parse_event, slug, RATE,
};
use nord_tools::sweep_load::{build_engine_at, flag, load_sounds, PianoCache, SynthCache};
use nord_tools::wav_io::write_wav;
use serde_json::json;
use std::collections::HashMap;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

struct Job<'a> {
    archive: &'a Ns4BackupArchive,
    backup: &'a str,
    out: &'a Path,
    events: &'a [TimedEvent],
    frames: usize,
    options: &'a FirmwareOptions,
    dry: bool,
    tag: &'a str,
}

/// Extracts `entry` of the backup to `dir/<slug>.<ext>` once; returns the path.
fn extract(job: &Job, file: &mut File, entry: &str, dir: &str) -> Result<PathBuf, String> {
    let ext = Path::new(entry)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("bin");
    let path = job.out.join(dir).join(format!("{}.{ext}", slug(entry)));
    if !path.exists() {
        let bytes = job
            .archive
            .read_entry(file, entry)
            .map_err(|e| e.to_string())?;
        // unique temp name: two programs may bind the same sound at once
        let tmp = path.with_extension(format!("tmp{:?}", std::thread::current().id()));
        std::fs::write(&tmp, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    }
    Ok(path)
}

/// The renders of one program as `(name, effects off, piano muted)`.
fn variants_of(dry: bool, mixed_piano: bool) -> Vec<(&'static str, bool, bool)> {
    let mut out = vec![("wet", false, false)];
    if dry {
        out.push(("dry", true, false));
    }
    if mixed_piano {
        let muted: Vec<_> = out.iter().map(|v| (v.0, v.1, true)).collect();
        out.extend(muted);
    }
    out
}

fn render(job: &Job, entry: &str) -> Result<serde_json::Value, String> {
    let mut file = File::open(job.backup).map_err(|e| e.to_string())?;
    let program = extract(job, &mut file, entry, "progs")?;
    let bytes = std::fs::read(&program).map_err(|e| e.to_string())?;
    let decode = || {
        CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .map_err(|e| e.to_string())
    };
    let mut prog = decode()?;
    let refs = job.archive.resolve_program_sounds(&prog);
    let (mut pianos, mut synths): (PianoCache, SynthCache) = (HashMap::new(), HashMap::new());
    load_sounds(job.archive, &mut file, &refs, &mut pianos, &mut synths);
    let name = slug(entry);
    let dry_program = program.with_extension("dry.ns4p");
    std::fs::write(&dry_program, dry_program_bytes(&bytes)?).map_err(|e| e.to_string())?;
    let layers = engines(&prog);
    // a mixed program also gets variants without its piano, which the oracle does not play there
    let mixed_piano = layers.len() > 1 && layers.contains(&"piano");
    for (variant, dry, no_piano) in variants_of(job.dry, mixed_piano) {
        let mut p = decode()?;
        if dry {
            make_dry(&mut p);
        }
        if no_piano {
            mute_piano(&mut p);
        }
        let mut engine = build_engine_at(RATE as f32, &p, &refs, &pianos, &synths, job.options);
        let (l, r) = render_timeline(&mut engine, job.events, job.frames);
        let np = if no_piano { "-np" } else { "" };
        let wav = job
            .out
            .join("native")
            .join(format!("{name}.{variant}{np}{}.wav", job.tag));
        std::fs::write(wav, write_wav(&[l, r], RATE.round() as u32)).map_err(|e| e.to_string())?;
    }
    let sounds = oracle_sounds(&prog, &refs);
    let mut sound = |entry: &Option<String>| -> Result<Option<String>, String> {
        entry
            .as_ref()
            .map(|e| extract(job, &mut file, e, "sounds").map(|p| p.display().to_string()))
            .transpose()
    };
    Ok(json!({
        "entry": entry,
        "slug": name,
        "program": program.display().to_string(),
        "dry_program": dry_program.display().to_string(),
        "engines": layers,
        "master_compressor": prog.global.master_compressor,
        "transpose": prog.global.transpose_enabled.then_some(prog.global.transpose),
        "fx": fx_summary(&mut prog),
        "reverb_type": oracle_reverb_type(&mut prog),
        "sample": sound(&sounds.sample)?,
        "sample_stand_in": sounds.sample_stand_in,
        "sample_octave": sounds.sample_octave,
        "piano": sound(&sounds.piano)?,
        "piano_layer": sounds.piano_layer.to_string(),
        "piano_one_of_two": sounds.piano_one_of_two,
    }))
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage =
        "usage: lle_census_native <backup.ns4b> <out> --event TICK:on:NOTE:VEL... --ticks N";
    let [backup, out, ..] = args.as_slice() else {
        return Err(usage.into());
    };
    let events = args
        .windows(2)
        .filter(|w| w[0] == "--event")
        .map(|w| parse_event(&w[1]))
        .collect::<Result<Vec<_>, _>>()?;
    let ticks: u64 = flag(&args, "--ticks")
        .and_then(|v| v.parse().ok())
        .ok_or(usage)?;
    let archive = Ns4BackupArchive::open(backup).map_err(|e| e.to_string())?;
    let out = PathBuf::from(out);
    for d in ["progs", "native", "sounds"] {
        std::fs::create_dir_all(out.join(d)).map_err(|e| e.to_string())?;
    }
    let mut entries: Vec<String> = archive
        .entries_with_ext(".ns4p")
        .iter()
        .map(|e| e.name.clone())
        .collect();
    if let Some(f) = flag(&args, "--only-file") {
        let wanted = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        entries.retain(|e| wanted.lines().any(|w| w == e));
    }
    let options = FirmwareOptions::from_args(&args)?;
    let tag = flag(&args, "--tag").cloned().unwrap_or_default();
    let job = Job {
        archive: &archive,
        backup,
        out: &out,
        events: &events,
        frames: frame_of_tick(ticks),
        options: &options,
        dry: !args.iter().any(|a| a == "--no-dry"),
        tag: &tag,
    };
    let jobs: usize = flag(&args, "--jobs")
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .max(1);
    let next = AtomicUsize::new(0);
    let rows = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs {
            // the FX chains need a larger stack than the default of a spawned thread
            std::thread::Builder::new()
                .stack_size(32 << 20)
                .spawn_scoped(s, || loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(entry) = entries.get(i) else { break };
                    let row =
                        render(&job, entry).unwrap_or_else(|e| json!({"entry": entry, "error": e}));
                    if let Ok(mut r) = rows.lock() {
                        r.push((i, row.to_string()));
                    }
                })
                .expect("spawn render thread");
        }
    });
    let mut rows = rows.into_inner().map_err(|e| e.to_string())?;
    rows.sort_by_key(|r| r.0);
    let text: String = rows.iter().map(|(_, r)| format!("{r}\n")).collect();
    std::fs::write(out.join(format!("index{tag}.jsonl")), text).map_err(|e| e.to_string())?;
    println!("{} programs written to {}", rows.len(), out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mixed_piano_program_is_also_rendered_without_its_piano() {
        assert_eq!(variants_of(false, false), vec![("wet", false, false)]);
        assert_eq!(
            variants_of(true, true),
            vec![
                ("wet", false, false),
                ("dry", true, false),
                ("wet", false, true),
                ("dry", true, true),
            ]
        );
    }
}
