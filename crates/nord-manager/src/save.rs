//! Writes the plan into a new backup: the base backup is copied entry by entry and only the
//! changed programs, plus the pianos and samples they need, are written
//! (`nord_core::cbin::rewrite_backup_file`, `docs/specs/cbin-and-presets.md` section 5.5).

use crate::error::ManagerError;
use crate::library::{Library, SoundHashes};
use crate::plan::Plan;
use nord_core::cbin::{
    rewrite_backup_file, store_edits, CbinFile, EntryEdit, ProgramPut, SlotIndex,
};
use std::collections::HashSet;
use std::path::Path;

/// Folder for an imported piano whose bundle path is not under `Piano/`.
/// ASSUMED: the instrument finds pianos by the name hash of the file stem, not by folder
/// (the factory backup keeps them in `Piano/<Type>/`); confirm by restoring on hardware.
pub const IMPORTED_PIANO_DIR: &str = "Piano/Imported/";
/// Folder for an imported sample whose bundle path is not under `Samp Lib/` (same ASSUMED).
pub const IMPORTED_SAMPLE_DIR: &str = "Samp Lib/Imported/";

/// What a save will do (shown before writing and reported after).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SaveSummary {
    /// Programs written (placed, moved or renamed).
    pub programs: usize,
    /// Slots emptied.
    pub cleared: usize,
    /// Pianos and samples copied in from other libraries.
    pub sounds_added: Vec<String>,
    /// Bytes of those copied sounds.
    pub sound_bytes: u64,
    /// Sounds a placed program uses that no open library holds (the program plays without them).
    pub sounds_missing: usize,
}

/// Archive edits for `plan` over its base library `libs[plan.base]`.
pub fn edits(plan: &Plan, libs: &[Library]) -> Result<(Vec<EntryEdit>, SaveSummary), ManagerError> {
    let base = libs.get(plan.base).ok_or(ManagerError::BaseNotOpen)?;
    let index = slot_index(base);
    let mut summary = SaveSummary::default();
    let mut puts = Vec::new();
    let mut cleared = Vec::new();
    let mut sound_edits = Vec::new();
    let mut have: HashSet<String> = base
        .archive
        .entries()
        .iter()
        .map(|e| e.name.clone())
        .collect();

    for ((bank, loc), slot) in plan.changes() {
        let Some(slot) = slot else {
            cleared.push((bank, loc));
            summary.cleared += 1;
            continue;
        };
        let src = libs
            .get(slot.lib)
            .ok_or_else(|| ManagerError::LibraryClosed(slot.name.clone()))?;
        let bytes = src.read(&slot.entry)?;
        let file =
            CbinFile::parse(&bytes).map_err(|e| ManagerError::format(slot.entry.as_str(), e))?;
        puts.push(
            ProgramPut::from_file(bank, loc, &slot.name, &file)
                .map_err(|e| ManagerError::format(slot.entry.as_str(), e))?,
        );
        summary.programs += 1;
        if slot.lib != plan.base {
            copy_sounds(base, src, &bytes, &mut have, &mut sound_edits, &mut summary)?;
        }
    }
    let mut all = store_edits(&index, &puts, &cleared, &[]);
    all.extend(sound_edits);
    Ok((all, summary))
}

/// Adds the pianos / samples of `program` that `base` lacks, read from `src`.
fn copy_sounds(
    base: &Library,
    src: &Library,
    program: &[u8],
    have: &mut HashSet<String>,
    out: &mut Vec<EntryEdit>,
    summary: &mut SaveSummary,
) -> Result<(), ManagerError> {
    let h = SoundHashes::of_bytes(program);
    let pianos = h.pianos.iter().map(|&x| {
        (
            base.piano_entry(x).is_some(),
            src.piano_entry(x),
            IMPORTED_PIANO_DIR,
        )
    });
    let samples = h.samples.iter().map(|&x| {
        (
            base.sample_entry(x).is_some(),
            src.sample_entry(x),
            IMPORTED_SAMPLE_DIR,
        )
    });
    for (in_base, found, fallback) in pianos.chain(samples) {
        if in_base {
            continue;
        }
        let Some(entry) = found else {
            summary.sounds_missing += 1;
            continue;
        };
        let name = dest_path(entry, fallback);
        if !have.insert(name.clone()) {
            continue; // already copied for another program
        }
        summary.sound_bytes += src.entry_size(entry);
        summary.sounds_added.push(name.clone());
        out.push(EntryEdit::Put {
            name,
            data: src.read(entry)?,
        });
    }
    Ok(())
}

/// Path of an imported sound: kept when it already sits in the backup's `Piano/` or
/// `Samp Lib/` tree, else the file name under `fallback`.
pub fn dest_path(entry: &str, fallback: &str) -> String {
    if entry.starts_with("Piano/") || entry.starts_with("Samp Lib/") {
        entry.to_string()
    } else {
        let file = entry.rsplit('/').next().unwrap_or(entry);
        format!("{fallback}{file}")
    }
}

fn slot_index(base: &Library) -> SlotIndex {
    SlotIndex {
        programs: base
            .programs
            .iter()
            .map(|p| (p.bank, p.loc, p.entry.clone()))
            .collect(),
        lives: Vec::new(),
        names: base
            .archive
            .entries()
            .iter()
            .map(|e| e.name.clone())
            .collect(),
    }
}

/// Writes the new backup to `dst` (must differ from the base file).
pub fn save(plan: &Plan, libs: &[Library], dst: &Path) -> Result<SaveSummary, ManagerError> {
    let base = libs.get(plan.base).ok_or(ManagerError::BaseNotOpen)?;
    let src = base.path().ok_or(ManagerError::BaseNotAFile)?;
    let (edits, summary) = edits(plan, libs)?;
    rewrite_backup_file(src, dst, &edits).map_err(|e| ManagerError::io(dst, e))?;
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::{archive, base, bundle, program};

    fn names(edits: &[EntryEdit]) -> Vec<String> {
        edits
            .iter()
            .map(|e| match e {
                EntryEdit::Put { name, .. } => format!("+{name}"),
                EntryEdit::Remove { name } => format!("-{name}"),
            })
            .collect()
    }

    #[test]
    fn an_unchanged_plan_writes_nothing() {
        let libs = vec![base()];
        let (e, s) = edits(&Plan::new(0, &libs[0]), &libs).unwrap();
        assert!(e.is_empty());
        assert_eq!(s, SaveSummary::default());
    }

    #[test]
    fn a_bundle_program_brings_its_piano_and_sample_into_the_backup() {
        let libs = vec![base(), bundle()];
        let mut plan = Plan::new(0, &libs[0]);
        plan.place((1, 0), 1, "Program/Bank G/Lo-Fi.ns4p", "Lo-Fi");
        let (e, s) = edits(&plan, &libs).unwrap();
        assert_eq!(
            names(&e),
            vec![
                "+Program/Bank B/Lo-Fi.ns4p",
                "+Piano/Electric/EP Y.npno",
                "+Samp Lib/Samp Lib/Pad Z.nsmp4"
            ]
        );
        assert_eq!(s.programs, 1);
        assert_eq!(s.sound_bytes, 4 + 5);
        assert_eq!(s.sounds_missing, 0);
        // The program is re-headed to its new slot.
        let EntryEdit::Put { data, .. } = &e[0] else {
            panic!()
        };
        let f = CbinFile::parse(data).unwrap();
        assert_eq!((f.header.bank_index, f.header.location_index), (1, 0));
        assert!(f.checksum_ok());
    }

    #[test]
    fn sounds_the_base_has_are_not_copied_and_missing_ones_are_counted() {
        // Uses `Grand X` (in the base) and `Gone` (nowhere).
        let p = program(2, 0, Some("Grand X"), Some("Gone"));
        let src =
            crate::library::Library::from_bytes("src", archive(&[("Program/Bank C/P.ns4p", &p)]))
                .unwrap();
        let libs = vec![base(), src];
        let mut plan = Plan::new(0, &libs[0]);
        plan.place((2, 0), 1, "Program/Bank C/P.ns4p", "P");
        plan.place((2, 1), 1, "Program/Bank C/P.ns4p", "P copy");
        let (e, s) = edits(&plan, &libs).unwrap();
        assert_eq!(e.len(), 2, "two programs, no sound entry");
        assert_eq!(s.sounds_missing, 2);
        assert!(s.sounds_added.is_empty());
    }

    #[test]
    fn rename_move_and_clear_inside_the_base_become_puts_and_removes() {
        let libs = vec![base()];
        let mut plan = Plan::new(0, &libs[0]);
        plan.rename((0, 0), "Warm Pad");
        plan.clear((0, 1));
        let (e, s) = edits(&plan, &libs).unwrap();
        assert_eq!(
            names(&e),
            vec![
                "+Program/Bank A/Warm Pad.ns4p",
                "-Program/Bank A/Bright.ns4p",
                "-Program/Bank A/Warm.ns4p"
            ]
        );
        assert_eq!((s.programs, s.cleared), (1, 1));
    }

    #[test]
    fn imported_paths_stay_in_the_backup_tree() {
        assert_eq!(
            dest_path("Piano/Grand/A.npno", IMPORTED_PIANO_DIR),
            "Piano/Grand/A.npno"
        );
        assert_eq!(
            dest_path("Other/x/B.npno", IMPORTED_PIANO_DIR),
            "Piano/Imported/B.npno"
        );
        assert_eq!(
            dest_path("C.nsmp4", IMPORTED_SAMPLE_DIR),
            "Samp Lib/Imported/C.nsmp4"
        );
    }

    #[test]
    fn save_writes_a_backup_that_reopens_with_the_new_program() {
        let dir = std::env::temp_dir().join(format!("ndm-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let base_path = dir.join("base.ns4b");
        let p0 = program(0, 0, None, None);
        std::fs::write(&base_path, archive(&[("Program/Bank A/One.ns4p", &p0)])).unwrap();
        let libs = vec![crate::library::Library::open(&base_path).unwrap(), bundle()];
        let mut plan = Plan::new(0, &libs[0]);
        plan.place((0, 1), 1, "Program/Bank G/Lo-Fi.ns4p", "Lo-Fi");
        let out = dir.join("out.ns4b");
        let s = save(&plan, &libs, &out).unwrap();
        assert_eq!(s.sounds_added.len(), 2);
        let back = crate::library::Library::open(&out).unwrap();
        let progs: Vec<_> = back
            .programs
            .iter()
            .map(|p| (p.name.as_str(), p.loc))
            .collect();
        assert_eq!(progs, vec![("One", 0), ("Lo-Fi", 1)]);
        assert_eq!(back.programs[1].missing_sounds, 0, "its sounds came along");
        // Saving onto the base itself is refused.
        assert!(save(&plan, &libs, &base_path).is_err());
        // An in-memory base cannot be saved.
        let mem = vec![base()];
        assert!(save(&Plan::new(0, &mem[0]), &mem, &out).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
