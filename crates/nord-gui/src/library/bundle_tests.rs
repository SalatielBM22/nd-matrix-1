//! Nord Sound Manager bundles (`.ns4pbundle`) open as a library, alone or next to a `.ns4b`.
//!
//! The fixture copies the layout of real Nord bundles (EMPIRICAL: `Ondre J Signature EPs
//! Bundle.np4pbundle` and `Parris_Bowens_Signature_Sound_Bank_Bundle_52_MB.nw2pbundle` from the
//! Nord website): `ZIP_STORED` entries `Program/Bank <letter>/<name>.<ext>`,
//! `Piano/<Type>/<name>.npno`, `Samp Lib/<folder>/<name>.<ext>` and a `meta.xml` whose root is
//! `<bundle ...>` (not `<backup ...>`), listing each program with its piano / sample `dep<n>`.

use super::support::build_synthetic_zip_stored;
use super::*;
use std::io::Write;

const BUNDLE_META: &[u8] = br#"<?xml version="1.0" encoding="utf-8"?>
<bundle version="1" product="46" product_version="166" content_version="0" source="-1">
  <file name="Program/Bank G/Lo-Fi Keys.ns4p" depCnt="2" dep0="Piano/Electric/EP Bundle.npno" dep1="Samp Lib/Samp Lib/Pad Bundle.nsmp4"/>
</bundle>"#;

fn write_temp(name: &str, bytes: &[u8]) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("ns4_gui_{}_{name}", std::process::id()));
    File::create(&path)
        .and_then(|mut f| f.write_all(bytes))
        .expect("write temp archive");
    path
}

fn program_bytes(name: &str, bank: u16, loc: u16) -> Vec<u8> {
    let prog = ProgramDecoded {
        name: name.to_string(),
        ..Default::default()
    };
    prog.to_cbin_file(bank, loc)
        .expect("to_cbin_file")
        .to_bytes()
}

fn bundle_bytes() -> Vec<u8> {
    let prog = program_bytes("Lo-Fi Keys", 6, 0);
    build_synthetic_zip_stored(&[
        ("Program/Bank G/Lo-Fi Keys.ns4p", &prog),
        (
            "Piano/Electric/EP Bundle.npno",
            b"not-decoded-until-clicked",
        ),
        (
            "Samp Lib/Samp Lib/Pad Bundle.nsmp4",
            b"not-decoded-until-clicked",
        ),
        ("meta.xml", BUNDLE_META),
    ])
}

#[test]
fn an_ns4pbundle_opens_as_the_library_and_its_program_loads() {
    let path = write_temp("open.ns4pbundle", &bundle_bytes());
    assert!(crate::file_picker::is_library_path(&path));

    let mut lib = BackupLibraryState::new();
    lib.open_backup_path(&path).expect("open bundle");
    assert_eq!(lib.programs, vec!["Program/Bank G/Lo-Fi Keys.ns4p"]);
    assert_eq!(lib.pianos, vec!["Piano/Electric/EP Bundle.npno"]);
    assert_eq!(lib.samples, vec!["Samp Lib/Samp Lib/Pad Bundle.nsmp4"]);
    // The `<bundle>` manifest is not a backup manifest: no version line, and no error.
    assert_eq!(lib.manifest_summary, None);
    assert_eq!(lib.error_message, None);

    let (audio, rx) = crate::audio::AudioHandle::new();
    let mut panel = crate::panel::Stage4PanelState::default();
    lib.load_program_entry("Program/Bank G/Lo-Fi Keys.ns4p", &mut panel, &audio);
    assert_eq!(panel.prog_title, "Lo-Fi Keys");
    assert!(matches!(
        rx.try_recv(),
        Ok(crate::audio::AudioCommand::LoadProgram(_))
    ));
    let _ = std::fs::remove_file(&path);
}

#[test]
fn an_ns4pbundle_added_to_an_open_backup_merges_its_entries() {
    let backup = build_synthetic_zip_stored(&[(
        "Program/Bank A/Warm Stage.ns4p",
        &program_bytes("Warm Stage", 0, 0),
    )]);
    let backup_path = write_temp("merge.ns4b", &backup);
    let bundle_path = write_temp("merge.ns4pbundle", &bundle_bytes());

    let mut lib = BackupLibraryState::new();
    lib.add_backup_path(&backup_path).expect("open backup");
    let merge = lib.add_backup_path(&bundle_path).expect("add bundle");
    assert!(!merge.primary && !merge.already_open);
    assert_eq!(merge.added, 3, "program, sample and piano of the bundle");
    assert!(lib
        .programs
        .contains(&"Program/Bank G/Lo-Fi Keys.ns4p".to_string()));
    assert!(lib
        .programs
        .contains(&"Program/Bank A/Warm Stage.ns4p".to_string()));
    assert_eq!(lib.pianos, vec!["Piano/Electric/EP Bundle.npno"]);
    let _ = std::fs::remove_file(&backup_path);
    let _ = std::fs::remove_file(&bundle_path);
}
