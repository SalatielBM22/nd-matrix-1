//! `piano_stream_census BACKUP.ns4b`: measures the stream edges and the step limit of every
//! factory piano (`docs/research/piano-stream-edges.md`). Reads local vendor data only (D20).

use std::fs::File;
use std::io::BufReader;

use nord_core::cbin::piano_sample::{decode_npno_stroke, NpnoInstrument};
use nord_core::cbin::Ns4BackupArchive;
use nord_tools::piano_stream_census::{Census, StrokeData};

fn run(path: &str) -> Result<(), String> {
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let file = File::open(path).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(file);
    let mut total = Census::default();
    for (idx, entry) in archive.entries().iter().enumerate() {
        if !entry.name.ends_with(".npno") {
            continue;
        }
        let bytes = archive
            .read_entry_by_index(&mut reader, idx)
            .map_err(|e| e.to_string())?;
        let inst = NpnoInstrument::parse(&bytes)?;
        let mut c = Census::default();
        for s in &inst.strokes {
            let (l, r) = decode_npno_stroke(s, &bytes)?;
            let chans = [(Some(l), s.init_left), (r, s.init_right)];
            for (pcm, init) in chans.into_iter() {
                let Some(pcm) = pcm else { continue };
                c.add_stroke(&StrokeData {
                    pcm: &pcm,
                    init,
                    loop_points: s
                        .loop_start
                        .zip(s.loop_end)
                        .map(|(a, b)| (a as usize, b as usize)),
                });
            }
        }
        for key in 0..128u8 {
            if let Some(root) = inst.root_key_for_note(key) {
                c.add_key(key, root, inst.cents_detune_for_note(key));
            }
        }
        println!("{}: {}", entry.name, c.line());
        total.merge(&c);
    }
    println!("TOTAL: {}", total.line());
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(path) = args.first() else {
        eprintln!("usage: piano_stream_census BACKUP.ns4b");
        std::process::exit(2);
    };
    if let Err(e) = run(path) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_missing_backup_is_an_error() {
        assert!(run("/nonexistent/backup.ns4b").is_err());
    }
}
