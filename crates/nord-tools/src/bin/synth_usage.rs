//! Usage histogram of the Synth layer parameters over the factory programs: how many sounding
//! layers and programs use each parameter value (derived counts only, no bank bytes).
//!
//! Usage: `synth_usage [<backup.ns4b>] [--json | --md] [--out FILE]`. Without a path the tool
//! reads `NS4_FACTORY_BACKUP` or `.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b`; when
//! no bank is found it prints a note and exits 0 (vendor data is never committed, D20 / D128).
//! Keep any dump in git-ignored `target/`. See `docs/research/synth-fast-engine-audit.md`.

use nord_core::cbin::Nsmp4Instrument;
use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_tools::sweep_load::flag;
use nord_tools::synth_usage::sample_facts::sample_facts;
use nord_tools::synth_usage::{Fact, Usage};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;

const BANK_NAME: &str = "Nord Stage 4 Factory Restore RevK v1.66.ns4b";

/// Bank path from the first non-flag argument, `NS4_FACTORY_BACKUP`, or `.reference/`.
fn bank_path(args: &[String]) -> Option<PathBuf> {
    let explicit = args
        .iter()
        .skip(1)
        .find(|a| !a.starts_with("--") && !is_flag_value(args, a));
    let p = explicit
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("NS4_FACTORY_BACKUP").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from(".reference").join(BANK_NAME));
    p.is_file().then_some(p)
}

/// `true` when `arg` is the value after `--out`.
fn is_flag_value(args: &[String], arg: &String) -> bool {
    flag(args, "--out").is_some_and(|v| v == arg)
}

/// Sample facts of one `.nsmp4` entry (empty when it does not parse).
fn instrument_facts(bytes: &[u8]) -> Vec<Fact> {
    let Ok(inst) = Nsmp4Instrument::parse(bytes) else {
        return Vec::new();
    };
    let strokes = inst.decode_strokes(bytes).unwrap_or_default();
    sample_facts(&inst, &strokes)
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = bank_path(&args) else {
        eprintln!("synth_usage: factory bank not found (pass a path, set NS4_FACTORY_BACKUP, or put it in .reference/); nothing to do");
        return Ok(());
    };
    let archive = Ns4BackupArchive::open(&path).map_err(|e| e.to_string())?;
    let mut file = BufReader::new(File::open(&path).map_err(|e| e.to_string())?);
    let mut usage = Usage::default();
    let mut cache: HashMap<String, Vec<Fact>> = HashMap::new();
    for (i, e) in archive.entries_with_ext(".ns4p").iter().enumerate() {
        let bytes = archive
            .read_entry(&mut file, &e.name)
            .map_err(|e| e.to_string())?;
        let prog = CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .map_err(|err| format!("{}: {err}", e.name))?;
        let refs = archive.resolve_program_sounds(&prog);
        usage.add_program_with(i, &prog, Some(&refs), &mut |entry| {
            if !cache.contains_key(entry) {
                let facts = archive
                    .read_entry(&mut file, entry)
                    .ok()
                    .map(|b| instrument_facts(&b))
                    .unwrap_or_default();
                cache.insert(entry.to_owned(), facts);
            }
            cache[entry].clone()
        });
    }
    let text = if args.iter().any(|a| a == "--md") {
        usage.to_markdown()
    } else {
        serde_json::to_string_pretty(&usage.to_json()).map_err(|e| e.to_string())?
    };
    match flag(&args, "--out") {
        Some(out) => std::fs::write(out, text).map_err(|e| e.to_string())?,
        None => println!("{text}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_missing_bank_gives_no_path_so_the_tool_returns_early() {
        assert!(bank_path(&args(&["synth_usage", "/nonexistent/bank.ns4b"])).is_none());
    }

    #[test]
    fn garbage_bytes_give_no_sample_facts() {
        assert!(instrument_facts(&[0u8; 16]).is_empty());
    }

    #[test]
    fn the_out_value_is_not_taken_for_the_bank_path() {
        let a = args(&["synth_usage", "--md", "--out", "/nonexistent/out.md"]);
        assert!(is_flag_value(&a, &a[3]));
        assert!(!is_flag_value(&a, &a[1]));
    }
}
