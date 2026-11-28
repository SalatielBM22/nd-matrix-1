//! Pedal-down level against pedal-up level of real `.npno` sounds (issue #679, D262).
//!
//! Usage: `cargo run --release -p nord-tools --bin piano_pedal_level -- <backup.ns4b> [name ...]`.
//! Sounds are chosen by a substring of the entry name (default: `Velvet Grand Med`, `Amber
//! Upright`, `Hybrid EP`, `Bright Grand`). Per sound, note (48, 60, 72) and velocity (32, 64,
//! 110) it prints the dB ratio of the default engine and of the legacy damper-stroke path.
//! Derived numbers only.

use nord_core::cbin::Ns4BackupArchive;
use nord_core::piano::NpnoSound;
use nord_tools::piano_pedal_level::ratio_db;
use std::fs::File;
use std::sync::Arc;

const NOTES: [u8; 3] = [48, 60, 72];
const VELOCITIES: [u8; 3] = [32, 64, 110];

fn run() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let path = args.next().ok_or("usage: <backup.ns4b> [name ...]")?;
    let mut names: Vec<String> = args.collect();
    if names.is_empty() {
        names = [
            "Velvet Grand Med",
            "Amber Upright",
            "Hybrid EP",
            "Bright Grand",
        ]
        .map(String::from)
        .to_vec();
    }
    let archive = Ns4BackupArchive::open(&path).map_err(|e| e.to_string())?;
    let mut file = File::open(&path).map_err(|e| e.to_string())?;
    println!("sound,note,velocity,default_db,legacy_db");
    for name in &names {
        let Some(entry) = archive
            .entries_with_ext(".npno")
            .into_iter()
            .find(|e| e.name.contains(name.as_str()))
        else {
            eprintln!("no .npno entry contains {name:?}");
            continue;
        };
        let bytes = archive
            .read_entry(&mut file, &entry.name)
            .map_err(|e| e.to_string())?;
        let sound = Arc::new(NpnoSound::from_npno_bytes(&bytes)?);
        for note in NOTES {
            for vel in VELOCITIES {
                println!(
                    "{name},{note},{vel},{:.2},{:.2}",
                    ratio_db(&sound, false, note, vel),
                    ratio_db(&sound, true, note, vel)
                );
            }
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sweep_is_nine_points_per_sound() {
        assert_eq!(NOTES.len() * VELOCITIES.len(), 9);
    }
}
