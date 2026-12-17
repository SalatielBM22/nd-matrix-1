//! Exports chosen programs, with the pianos and samples they use, as a `.ns4pbundle`.
//!
//! Layout and manifest follow the Sound Manager bundles (`docs/specs/cbin-and-presets.md`
//! section 2.3, EMPIRICAL from two Nord bundles): `ZIP_STORED` entries
//! `Program/Bank <letter>/<name>.ns4p`, the sounds under their library paths, and a `meta.xml`
//! `<bundle>` listing each program with `depCnt` / `dep<n>`.
//! ASSUMED: `product="46"` with `product_version="166"` (the Stage 4 id of the backup manifest
//! and the OS of the factory bank) is accepted by Nord Sound Manager; confirm by dragging an
//! exported bundle into it.

use crate::error::ManagerError;
use crate::library::{stem, Library, SoundHashes};
use crate::save::{dest_path, IMPORTED_PIANO_DIR, IMPORTED_SAMPLE_DIR};
use crate::{bank_letter, BANKS, PER_BANK};
use nord_core::cbin::{sanitize_stem, stored_archive, CbinFile, ProgramPut};
use std::path::Path;

/// One program to export: entry `entry` of library `lib`, written as `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub lib: usize,
    pub entry: String,
    pub name: String,
}

/// What an export wrote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BundleReport {
    pub programs: usize,
    pub sounds: usize,
    pub sounds_missing: usize,
    pub bytes: u64,
}

/// The bundle bytes. Programs take the slots `A:11, A:12, ...` in pick order.
pub fn build(picks: &[Pick], libs: &[Library]) -> Result<(Vec<u8>, BundleReport), ManagerError> {
    let max = usize::from(BANKS * PER_BANK);
    if picks.is_empty() {
        return Err(ManagerError::NothingChosen);
    }
    if picks.len() > max {
        return Err(ManagerError::TooManyPrograms { max });
    }
    let mut report = BundleReport::default();
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut manifest_lines = Vec::new();
    let mut taken = std::collections::HashSet::new();
    let mut sound_entries: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();

    for (i, pick) in picks.iter().enumerate() {
        let lib = libs
            .get(pick.lib)
            .ok_or_else(|| ManagerError::LibraryClosed(pick.name.clone()))?;
        let bytes = lib.read(&pick.entry)?;
        let file =
            CbinFile::parse(&bytes).map_err(|e| ManagerError::format(pick.entry.as_str(), e))?;
        let (bank, loc) = (i as u16 / PER_BANK, i as u16 % PER_BANK);
        let put = ProgramPut::from_file(bank, loc, &pick.name, &file)
            .map_err(|e| ManagerError::format(pick.entry.as_str(), e))?;
        let mut path = format!("Program/Bank {}/{}.ns4p", bank_letter(bank), put.stem);
        let mut n = 2;
        while !taken.insert(path.clone()) {
            path = format!("Program/Bank {}/{} ({n}).ns4p", bank_letter(bank), put.stem);
            n += 1;
        }

        let h = SoundHashes::of_bytes(&bytes);
        let mut deps = Vec::new();
        let pianos = h
            .pianos
            .iter()
            .map(|&x| (lib.piano_entry(x), IMPORTED_PIANO_DIR));
        let samples = h
            .samples
            .iter()
            .map(|&x| (lib.sample_entry(x), IMPORTED_SAMPLE_DIR));
        for (found, fallback) in pianos.chain(samples) {
            let Some(src) = found else {
                report.sounds_missing += 1;
                continue;
            };
            let dst = dest_path(src, fallback);
            let data = lib.read(src)?;
            if let Some(&existing_idx) = sound_entries.get(&dst) {
                if entries[existing_idx].1 != data {
                    return Err(ManagerError::SoundPathConflict { path: dst });
                }
            } else {
                taken.insert(dst.clone());
                let idx = entries.len();
                entries.push((dst.clone(), data));
                sound_entries.insert(dst.clone(), idx);
                report.sounds += 1;
            }
            deps.push(dst);
        }
        manifest_lines.push(manifest_line(&path, &deps));
        entries.push((path, put.bytes));
        report.programs += 1;
    }

    let meta = manifest(&manifest_lines);
    entries.push(("meta.xml".into(), meta.into_bytes()));
    let refs: Vec<(&str, &[u8])> = entries
        .iter()
        .map(|(n, d)| (n.as_str(), d.as_slice()))
        .collect();
    let zip = stored_archive(&refs).map_err(|e| ManagerError::format("bundle", e))?;
    report.bytes = zip.len() as u64;
    Ok((zip, report))
}

/// Writes the bundle of `picks` to `dst` atomically via a temporary sibling file.
pub fn export(picks: &[Pick], libs: &[Library], dst: &Path) -> Result<BundleReport, ManagerError> {
    if crate::save::path_is_open(libs, dst) {
        return Err(ManagerError::DestinationIsOpen(dst.display().to_string()));
    }
    let (zip, report) = build(picks, libs)?;
    write_atomic(dst, &zip).map_err(|e| ManagerError::io(dst, e))?;
    Ok(report)
}

fn write_atomic(dst: &Path, data: &[u8]) -> std::io::Result<()> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let file_name = dst.file_name().and_then(|s| s.to_str()).unwrap_or("bundle");
    let tmp = dst.with_file_name(format!(".{file_name}.tmp-{}-{seq}", std::process::id()));
    if let Err(e) = std::fs::write(&tmp, data) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = std::fs::rename(&tmp, dst) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// A pick for program `entry` of `lib` under its own name.
pub fn pick(lib: usize, entry: &str) -> Pick {
    Pick {
        lib,
        entry: entry.to_string(),
        name: sanitize_stem(&stem(entry)),
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn manifest_line(program: &str, deps: &[String]) -> String {
    let mut line = format!(
        "  <file name=\"{}\" depCnt=\"{}\"",
        xml_escape(program),
        deps.len()
    );
    for (i, d) in deps.iter().enumerate() {
        line.push_str(&format!(" dep{i}=\"{}\"", xml_escape(d)));
    }
    line.push_str("/>");
    line
}

fn manifest(lines: &[String]) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<bundle version=\"1\" product=\"46\" \
         product_version=\"166\" content_version=\"0\" source=\"-1\">\n{}\n</bundle>\n",
        lines.join("\n")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::{base, bundle};

    #[test]
    fn an_export_holds_the_programs_their_sounds_and_a_bundle_manifest() {
        let libs = vec![base(), bundle()];
        let picks = vec![
            pick(1, "Program/Bank G/Lo-Fi.ns4p"),
            pick(0, "Program/Bank A/Warm.ns4p"),
            pick(0, "Program/Bank A/Warm.ns4p"),
        ];
        let (zip, r) = build(&picks, &libs).unwrap();
        assert_eq!((r.programs, r.sounds, r.sounds_missing), (3, 3, 0));

        let back = Library::from_bytes("out.ns4pbundle", zip).unwrap();
        let progs: Vec<_> = back
            .programs
            .iter()
            .map(|p| (p.entry.as_str(), p.bank, p.loc, p.sounds.len()))
            .collect();
        assert_eq!(
            progs,
            vec![
                ("Program/Bank A/Lo-Fi.ns4p", 0, 0, 2),
                ("Program/Bank A/Warm.ns4p", 0, 1, 1),
                ("Program/Bank A/Warm (2).ns4p", 0, 2, 1),
            ]
        );
        let meta = String::from_utf8(back.read("meta.xml").unwrap()).unwrap();
        assert!(meta.contains("<bundle version=\"1\" product=\"46\""));
        assert!(meta.contains(
            "<file name=\"Program/Bank A/Lo-Fi.ns4p\" depCnt=\"2\" \
             dep0=\"Piano/Electric/EP Y.npno\" dep1=\"Samp Lib/Samp Lib/Pad Z.nsmp4\"/>"
        ));
        assert!(meta.contains("Warm (2).ns4p\" depCnt=\"1\" dep0=\"Piano/Grand/Grand X.npno\""));
    }

    #[test]
    fn an_empty_choice_is_an_error_and_names_are_escaped() {
        assert_eq!(
            build(&[], &[base()]).unwrap_err(),
            ManagerError::NothingChosen
        );
        assert_eq!(
            manifest_line("Program/Bank A/R&B \"x\".ns4p", &[]),
            "  <file name=\"Program/Bank A/R&amp;B &quot;x&quot;.ns4p\" depCnt=\"0\"/>"
        );
    }

    #[test]
    fn export_writes_the_file() {
        let path = std::env::temp_dir().join(format!("ndm-exp-{}.ns4pbundle", std::process::id()));
        let r = export(&[pick(0, "Program/Bank A/Bright.ns4p")], &[base()], &path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().len(), r.bytes);
        // Exporting over an open library file is refused.
        let open = Library::open(&path).unwrap();
        let err = export(&[pick(0, "Program/Bank A/Bright.ns4p")], &[open], &path).unwrap_err();
        assert!(matches!(err, ManagerError::DestinationIsOpen(_)));
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn conflicting_sound_bytes_at_the_same_path_are_rejected() {
        use crate::library::fixtures::{archive, program};
        let p = program(0, 0, None, Some("Pad"));
        let lib_a = Library::from_bytes(
            "a.ns4pbundle",
            archive(&[
                ("Program/Bank A/One.ns4p", &p),
                ("Samp Lib/Imported/Pad.nsmp4", b"AAAA"),
            ]),
        )
        .unwrap();
        let lib_b = Library::from_bytes(
            "b.ns4pbundle",
            archive(&[
                ("Program/Bank A/Two.ns4p", &p),
                ("Samp Lib/Imported/Pad.nsmp4", b"BBBB"),
            ]),
        )
        .unwrap();
        let picks = vec![
            pick(0, "Program/Bank A/One.ns4p"),
            pick(1, "Program/Bank A/Two.ns4p"),
        ];
        let err = build(&picks, &[lib_a, lib_b]).unwrap_err();
        assert_eq!(
            err,
            ManagerError::SoundPathConflict {
                path: "Samp Lib/Imported/Pad.nsmp4".into()
            }
        );
    }
}
