//! `fx_same_input --work W --out DIR [--fx-on NAME,NAME] [--split SLUG,SLUG]`: for every census program with one sounding source and
//! effects, feeds the oracle's effects-off audio through the native rack of that program and
//! writes `DIR/<slug>.wav` at the oracle's scale. `W` is a `tools/lle_full_census.py` work
//! directory. With `--split`, writes instead a work directory with one variant of each named
//! program per effect kind. Driven by `tools/lle_fx_same_input.py`.

use nord_core::cbin::{CbinFile, ProgramDecoded};
use nord_core::render_opts::FirmwareOptions;
use nord_tools::full_census::{fx_with, only_effects_bytes, single_source, transfer, EFFECT_KINDS};
use nord_tools::sweep_load::build_engine_at;
use nord_tools::wav_io::{read_wav, write_wav};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Median dry level gap of the census, native minus oracle (**ASSUMED** as the scale between the
/// two): firmware routing and the piano oracle.
const OFFSET_DB: f32 = 10.55;
const PIANO_OFFSET_DB: f32 = 8.5;

fn program(path: &str) -> Result<ProgramDecoded, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    CbinFile::parse(&bytes)
        .and_then(|c| c.decode_program())
        .map_err(|e| format!("{path}: {e}"))
}

/// The row's native transfer, `None` when it does not qualify.
fn render(
    work: &Path,
    out: &Path,
    row: &Value,
    options: &FirmwareOptions,
) -> Result<Option<Value>, String> {
    let text = |k: &str| row[k].as_str().unwrap_or_default();
    let (slug, fx) = (text("slug"), text("fx"));
    let oracle = work.join("lle").join(format!("{slug}.dry.wav"));
    if fx.is_empty() || !oracle.exists() {
        return Ok(None);
    }
    let wet = program(text("program"))?;
    let Some(layer) = single_source(&wet) else {
        return Ok(None);
    };
    let bytes = std::fs::read(&oracle).map_err(|e| e.to_string())?;
    let (channels, rate) = read_wav(&bytes)?;
    let right = channels.get(1).unwrap_or(&channels[0]);
    let input: Vec<[f32; 2]> = channels[0]
        .iter()
        .zip(right)
        .map(|(&l, &r)| [l, r])
        .collect();
    let engine = |p: &ProgramDecoded| {
        let (pianos, synths) = (HashMap::new(), HashMap::new());
        let refs = Default::default();
        build_engine_at(rate as f32, p, &refs, &pianos, &synths, options)
    };
    let dry = program(text("dry_program"))?;
    let piano_only = row["engines"] == json!(["piano"]);
    let offset = if piano_only {
        PIANO_OFFSET_DB
    } else {
        OFFSET_DB
    };
    let frames = match transfer(&mut engine(&dry), &mut engine(&wet), layer, &input, offset) {
        Ok(f) => f,
        Err(e) => return Ok(Some(json!({"slug": slug, "error": e}))),
    };
    let (l, r): (Vec<f32>, Vec<f32>) = frames.iter().map(|f| (f[0], f[1])).unzip();
    let wav = out.join(format!("{slug}.wav"));
    std::fs::write(wav, write_wav(&[l, r], rate)).map_err(|e| e.to_string())?;
    Ok(Some(
        json!({"slug": slug, "fx": fx, "engines": row["engines"], "layer": layer}),
    ))
}

/// The effect kinds on in an `fx` cell such as `org:amp,rvb`.
fn kinds_in(fx: &str) -> Vec<&'static str> {
    let on = |kind: &str| {
        fx.split(' ').any(|b| {
            b.split(':')
                .nth(1)
                .unwrap_or("")
                .split(',')
                .any(|k| k == kind)
        })
    };
    EFFECT_KINDS.into_iter().filter(|k| on(k)).collect()
}

/// Writes one variant of each of `slugs` per effect kind it has on, with only that kind, into
/// the census layout under `out` (the oracle's dry audio copied beside it).
fn split(work: &Path, out: &Path, slugs: &[&str]) -> Result<(), String> {
    let (progs, lle) = (out.join("progs"), out.join("lle"));
    std::fs::create_dir_all(&progs).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&lle).map_err(|e| e.to_string())?;
    let index = std::fs::read_to_string(work.join("index.jsonl")).map_err(|e| e.to_string())?;
    let mut rows = String::new();
    for line in index.lines() {
        let row: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let slug = row["slug"].as_str().unwrap_or_default().to_string();
        if !slugs.contains(&slug.as_str()) {
            continue;
        }
        let path = row["program"].as_str().unwrap_or_default();
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        for kind in kinds_in(row["fx"].as_str().unwrap_or_default()) {
            let name = format!("{slug}.{kind}");
            let file = progs.join(format!("{name}.ns4p"));
            let one = only_effects_bytes(&bytes, &[kind])?;
            std::fs::write(&file, one).map_err(|e| e.to_string())?;
            std::fs::copy(
                work.join("lle").join(format!("{slug}.dry.wav")),
                lle.join(format!("{name}.dry.wav")),
            )
            .map_err(|e| e.to_string())?;
            let mut new = row.clone();
            new["slug"] = json!(name);
            new["fx"] = json!(format!("one:{kind}"));
            new["program"] = json!(file.display().to_string());
            if kind != "rvb" {
                new["reverb_type"] = Value::Null;
            }
            rows.push_str(&format!("{new}\n"));
        }
    }
    std::fs::write(out.join("index.jsonl"), rows).map_err(|e| e.to_string())
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(PathBuf::from)
            .ok_or(format!(
                "usage: fx_same_input --work W --out DIR (no {flag})"
            ))
    };
    let (work, out) = (value("--work")?, value("--out")?);
    if let Ok(slugs) = value("--split") {
        let slugs = slugs.display().to_string();
        return split(&work, &out, &slugs.split(',').collect::<Vec<_>>());
    }
    let on = value("--fx-on").map(|v| v.display().to_string());
    let options = FirmwareOptions {
        fx: fx_with(on.as_deref().unwrap_or(""))?,
        ..FirmwareOptions::default()
    };
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let index = std::fs::read_to_string(work.join("index.jsonl")).map_err(|e| e.to_string())?;
    let mut rows = String::new();
    for line in index.lines() {
        let row: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        if let Some(done) = render(&work, &out, &row, &options)? {
            rows.push_str(&format!("{done}\n"));
        }
    }
    let count = rows.lines().count();
    std::fs::write(out.join("index.jsonl"), rows).map_err(|e| e.to_string())?;
    println!("{count} programs rendered to {}", out.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_kinds_of_every_block_are_listed_once_in_chain_order() {
        assert_eq!(kinds_in("syn1:rvb,amp syn2:rvb"), ["amp", "rvb"]);
        assert!(kinds_in("").is_empty());
    }
}
