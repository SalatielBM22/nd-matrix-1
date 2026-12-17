//! Texts and small pure helpers of the window: file types, slot captions, status messages.

use crate::bundle::BundleReport;
use crate::plan::SlotId;
use crate::save::SaveSummary;
use crate::slot_label;
use std::path::Path;

/// Extensions the manager opens: the backup and every Nord bundle (same list as the emulator,
/// `nord-gui/src/file_picker.rs` `LIBRARY_EXTS`).
pub(super) const OPEN_EXTS: &[&str] = &[
    "ns4b",
    "ns4pbundle",
    "ns3fb",
    "np4pbundle",
    "np5pbundle",
    "ne6pbundle",
    "ng2pbundle",
    "nw2pbundle",
];

/// Longest name shown on a slot button (the full name is in the edit field).
const SLOT_CHARS: usize = 14;

/// `"1 program"` / `"2 programs"`.
pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn extension_is(path: &Path, accepted: &[&str]) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| accepted.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// `true` when `path` has an extension the manager opens.
pub(super) fn is_openable(path: &Path) -> bool {
    extension_is(path, OPEN_EXTS)
}

/// `true` when `path` is a backup (`.ns4b`), which can serve as the base.
pub(super) fn is_backup(path: &Path) -> bool {
    extension_is(path, &["ns4b"])
}

/// Default name of the saved backup: `<base>-organized.ns4b` next to the base.
pub(super) fn suggested_save_name(base: &str) -> String {
    let stem = base.strip_suffix(".ns4b").unwrap_or(base);
    format!("{stem}-organized.ns4b")
}

/// One line about a finished save.
pub(super) fn save_message(s: &SaveSummary, dst: &Path) -> String {
    let mut msg = format!(
        "Saved {}: {}, {} emptied, {} copied ({:.1} MB).",
        dst.display(),
        count(s.programs, "program", "programs"),
        count(s.cleared, "slot", "slots"),
        count(s.sounds_added.len(), "sound file", "sound files"),
        s.sound_bytes as f64 / 1e6
    );
    if s.sounds_missing > 0 {
        msg.push_str(&format!(
            " Warning: {} used by the placed programs {} in no open library.",
            count(s.sounds_missing, "sound", "sounds"),
            if s.sounds_missing == 1 { "is" } else { "are" },
        ));
    }
    msg
}

/// One line about a finished export.
pub(super) fn export_message(r: &BundleReport, dst: &Path) -> String {
    let mut msg = format!(
        "Bundle saved {}: {}, {} ({:.1} MB).",
        dst.display(),
        count(r.programs, "program", "programs"),
        count(r.sounds, "sound file", "sound files"),
        r.bytes as f64 / 1e6
    );
    if r.sounds_missing > 0 {
        msg.push_str(&format!(
            " Warning: {} not found in their library.",
            count(r.sounds_missing, "sound is", "sounds are")
        ));
    }
    msg
}

/// Text of a slot button: label and name.
pub(super) fn slot_text(slot: SlotId, name: Option<&str>) -> String {
    let name = name.unwrap_or("—");
    let short: String = if name.chars().count() > SLOT_CHARS {
        name.chars().take(SLOT_CHARS - 1).chain(['…']).collect()
    } else {
        name.to_string()
    };
    format!("{}\n{short}", slot_label(slot.0, slot.1))
}

/// Hover text of a program in the library list.
pub(super) fn sounds_tooltip(sounds: &[String], missing: usize) -> String {
    let mut s = if sounds.is_empty() {
        "Uses no piano or sample of this library.".to_string()
    } else {
        format!("Uses:\n{}", sounds.join("\n"))
    };
    if missing > 0 {
        s.push_str(&format!(
            "\n⚠ {} not in this library.",
            count(missing, "sound is", "sounds are")
        ));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backups_and_bundles_open_and_other_files_do_not() {
        assert!(is_openable(Path::new("Factory.NS4B")));
        assert!(is_openable(Path::new("Pack.ns4pbundle")));
        assert!(is_openable(Path::new("x.ns3fb")));
        assert!(!is_openable(Path::new("x.ns4p")));
        assert!(!is_openable(Path::new("ns4b")));
        assert!(is_backup(Path::new("a.ns4b")));
        assert!(!is_backup(Path::new("a.ns4pbundle")));
    }

    #[test]
    fn counts_use_the_singular_for_one() {
        assert_eq!(count(1, "program", "programs"), "1 program");
        assert_eq!(count(0, "program", "programs"), "0 programs");
        assert_eq!(count(2, "program", "programs"), "2 programs");
    }

    #[test]
    fn slot_captions_and_save_names() {
        assert_eq!(
            suggested_save_name("Factory.ns4b"),
            "Factory-organized.ns4b"
        );
        assert_eq!(suggested_save_name("Other"), "Other-organized.ns4b");
        assert_eq!(slot_text((1, 9), Some("Pad")), "B:22\nPad");
        assert_eq!(slot_text((0, 0), None), "A:11\n—");
        assert_eq!(
            slot_text((0, 1), Some("Grand Imperial Hall")),
            "A:12\nGrand Imperia…"
        );
    }

    #[test]
    fn finished_jobs_are_reported_with_their_warnings() {
        let s = SaveSummary {
            programs: 2,
            sounds_missing: 1,
            ..Default::default()
        };
        let m = save_message(&s, Path::new("out.ns4b"));
        assert!(m.starts_with("Saved out.ns4b: 2 programs, 0 slots emptied"));
        assert!(m.contains("Warning: 1 sound used by the placed programs is in no open library."));
        let ok = save_message(&SaveSummary::default(), Path::new("o.ns4b"));
        assert!(!ok.contains("Warning"));

        let r = BundleReport {
            programs: 1,
            sounds: 2,
            sounds_missing: 2,
            bytes: 1_500_000,
        };
        let m = export_message(&r, Path::new("p.ns4pbundle"));
        assert!(m.contains("1 program, 2 sound files (1.5 MB)"));
        assert!(m.contains("2 sounds are not found"));
    }

    #[test]
    fn tooltips_list_sounds_and_flag_missing_ones() {
        assert!(sounds_tooltip(&[], 2).contains("⚠ 2 sounds are not in this library."));
        assert!(sounds_tooltip(&["Piano/G/A.npno".into()], 0).starts_with("Uses:"));
        assert!(sounds_tooltip(&[], 0).starts_with("Uses no piano"));
    }
}
