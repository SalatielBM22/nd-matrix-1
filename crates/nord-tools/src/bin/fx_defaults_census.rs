//! `fx_defaults_census <backup.ns4b> [--out FILE]`: per firmware FX default word (ARM `Edt_*`
//! table, D101), in how many loaded FX chains of the 384 factory programs the saved value differs
//! from it. CSV: `word,chains,differ,differ_nonzero`. Numbers only (D20, D128).
use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_tools::fx_defaults_census::{add_program, to_csv, WordCount};
use std::fs::File;

fn main() -> Result<(), String> {
    let a: Vec<String> = std::env::args().collect();
    let path = a
        .get(1)
        .ok_or("usage: fx_defaults_census <backup.ns4b> [--out FILE]")?;
    let out = match a.iter().position(|s| s == "--out") {
        Some(i) => Some(a.get(i + 1).ok_or("--out needs a FILE")?.clone()),
        None => None,
    };
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut counts: Vec<WordCount> = Vec::new();
    let mut programs = 0usize;
    for e in archive.entries_with_ext(".ns4p") {
        let bytes = archive
            .read_entry(&mut file, &e.name)
            .map_err(|x| x.to_string())?;
        let prog = CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .map_err(|x| format!("{}: {x}", e.name))?;
        add_program(&mut counts, &prog);
        programs += 1;
    }
    let text = to_csv(&counts);
    eprintln!("{programs} programs");
    match out {
        Some(f) => std::fs::write(f, text).map_err(|e| e.to_string())?,
        None => print!("{text}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_census_csv_helper_is_the_one_the_binary_prints() {
        assert!(nord_tools::fx_defaults_census::to_csv(&[]).starts_with("word,"));
    }
}
