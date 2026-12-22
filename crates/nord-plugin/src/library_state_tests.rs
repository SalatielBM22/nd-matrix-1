//! Host project round trip of the library reference (D264, issue #669): the state blob the
//! host saves is read back into a fresh instance, which reopens the library, tolerates a missing
//! path and keeps the edits the user made over the program.

use crate::auto_library::support::{two_program_backup, write_two_program_backup};
use crate::auto_library::LibrarySource;
use crate::library_off_tests::{block, initialize, program_name};
use crate::library_state::LibraryStatus;
use crate::program_hold::Group;
use crate::NdMatrix1Plugin;
use nih_plug::prelude::*;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn plugin(source: LibrarySource) -> NdMatrix1Plugin {
    NdMatrix1Plugin {
        library_source: source,
        ..Default::default()
    }
}

/// What the host stores for the project.
fn save(p: &NdMatrix1Plugin) -> std::collections::BTreeMap<String, String> {
    p.params.serialize_fields()
}

fn restore(p: &NdMatrix1Plugin, blob: &std::collections::BTreeMap<String, String>) {
    p.params.deserialize_fields(blob);
}

fn project_with(user: Option<PathBuf>) -> NdMatrix1Plugin {
    plugin(LibrarySource::Project { user })
}

fn saved_project(file: &Path) -> std::collections::BTreeMap<String, String> {
    let mut a = plugin(LibrarySource::Path(file.to_path_buf()));
    initialize(&mut a);
    assert_eq!(program_name(&a).as_deref(), Some("First"));
    save(&a)
}

#[test]
fn a_project_reopens_its_library_without_the_users_setting() {
    let file = two_program_backup("proj-path");
    let blob = saved_project(&file);
    assert!(
        blob["library-state"].contains("proj-path"),
        "the path is in the blob"
    );

    let mut b = project_with(None); // no `ns4 library set` on this machine
    restore(&b, &blob);
    initialize(&mut b);
    let _ = std::fs::remove_file(&file);
    assert_eq!(program_name(&b).as_deref(), Some("First"));
    assert_eq!(b.params.library_state.status(), LibraryStatus::Ready);
}

#[test]
fn the_blob_holds_a_path_a_hash_and_one_program_but_no_archive() {
    let file = two_program_backup("proj-small");
    let blob = saved_project(&file);
    let _ = std::fs::remove_file(&file);
    let text = &blob["library-state"];
    // One program block (868 bytes as JSON numbers), never the archive or its samples.
    assert!(text.len() < 4096, "{} bytes: {text}", text.len());
    assert!(text.contains("head_hash") && text.contains("size"));
}

#[test]
fn a_state_without_the_new_key_loads_and_uses_the_users_library() {
    let file = two_program_backup("proj-old");
    let mut old = saved_project(&file);
    old.remove("library-state"); // a project saved before D264
    let mut b = project_with(Some(file.clone()));
    restore(&b, &old);
    initialize(&mut b);
    let _ = std::fs::remove_file(&file);
    assert_eq!(program_name(&b).as_deref(), Some("First"));
    assert_eq!(
        b.params.library_state.path(),
        Some(file),
        "recorded for the next save"
    );
}

#[test]
fn a_missing_library_keeps_the_state_says_so_and_loads_when_it_appears() {
    let file = two_program_backup("proj-missing");
    let blob = saved_project(&file);
    let _ = std::fs::remove_file(&file); // the volume is not mounted

    let mut b = project_with(None);
    restore(&b, &blob);
    initialize(&mut b);
    block(&mut b);
    assert_eq!(
        program_name(&b).as_deref(),
        Some("First"),
        "the project carries the program (TD-21)"
    );
    let msg = b
        .params
        .library_state
        .status()
        .message()
        .expect("a message");
    assert!(msg.starts_with("library not found: "), "{msg}");
    assert!(msg.contains("proj-missing"));
    assert_eq!(
        b.params.library_state.path(),
        Some(file.clone()),
        "state kept"
    );
    assert!(
        save(&b)["library-state"].contains("proj-missing"),
        "and saved again"
    );

    write_two_program_backup(&file, "First"); // mounted later
                                              // The program is already in; the worker retries for its sound banks.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while b.params.library_state.status() != LibraryStatus::Ready {
        assert!(std::time::Instant::now() < deadline, "banks not retried");
        block(&mut b);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = std::fs::remove_file(&file);
    assert_eq!(program_name(&b).as_deref(), Some("First"));
}

#[test]
fn the_edits_armed_over_the_program_survive_the_reload() {
    let file = two_program_backup("proj-edits");
    let mut a = plugin(LibrarySource::Path(file.clone()));
    initialize(&mut a);
    assert!(a.params.program_hold.owned_by_program(Group::Organ));
    // The user moves a drawbar: the host value differs from the one at the load.
    a.params.program_hold.set_test_value("drawbar_1_16", 0.123);
    a.params.program_hold.observe();
    assert!(a.params.program_hold.runs(Group::Organ));
    let blob = save(&a);

    let mut b = project_with(None);
    restore(&b, &blob);
    initialize(&mut b);
    let _ = std::fs::remove_file(&file);
    assert_eq!(program_name(&b).as_deref(), Some("First"));
    assert!(
        b.params.program_hold.runs(Group::Organ),
        "the restored edit wins over the loaded program"
    );
    assert!(
        b.params.program_hold.owned_by_program(Group::Synth),
        "untouched groups stay the program's"
    );
}

#[test]
fn without_edits_the_reloaded_program_owns_every_group() {
    let file = two_program_backup("proj-clean");
    let blob = saved_project(&file);
    let mut b = project_with(None);
    restore(&b, &blob);
    initialize(&mut b);
    let _ = std::fs::remove_file(&file);
    assert!(b.params.program_hold.owned_by_program(Group::Organ));
}

fn armed_in(blob: &std::collections::BTreeMap<String, String>) -> u32 {
    let v: serde_json::Value = serde_json::from_str(&blob["library-state"]).unwrap();
    v["hold_armed"].as_u64().unwrap() as u32
}

#[test]
fn a_project_saved_while_the_library_is_missing_keeps_the_edits() {
    let file = two_program_backup("proj-missing-edits");
    let mut a = plugin(LibrarySource::Path(file.clone()));
    initialize(&mut a);
    a.params.program_hold.set_test_value("drawbar_1_16", 0.123);
    a.params.program_hold.observe();
    let blob = save(&a);
    assert_ne!(armed_in(&blob), 0);
    let _ = std::fs::remove_file(&file); // the volume is gone when Logic reopens the project

    let mut b = project_with(None);
    restore(&b, &blob);
    initialize(&mut b);
    block(&mut b);
    let autosave = save(&b); // no program ever loaded in this session
    assert_eq!(
        armed_in(&autosave),
        armed_in(&blob),
        "the edits are saved again"
    );

    write_two_program_backup(&file, "First"); // mounted, and the project reopened from the autosave
    let mut c = project_with(None);
    restore(&c, &autosave);
    initialize(&mut c);
    let _ = std::fs::remove_file(&file);
    assert!(
        c.params.program_hold.runs(Group::Organ),
        "the edit still wins"
    );
}

#[test]
fn a_state_restored_after_the_first_initialize_switches_the_library() {
    let user = two_program_backup("proj-late-user");
    let project = two_program_backup("proj-late-project");
    write_two_program_backup(&project, "Renamed");
    let mut project_side = plugin(LibrarySource::Path(project.clone()));
    initialize(&mut project_side);
    let blob = save(&project_side);

    let mut b = project_with(Some(user.clone()));
    initialize(&mut b); // the host activated the instance before it restored the state
    assert_eq!(program_name(&b).as_deref(), Some("First"));
    restore(&b, &blob);
    initialize(&mut b); // nih-plug re-runs `initialize` after `state.load`
    let end = Instant::now() + Duration::from_secs(10);
    while program_name(&b).as_deref() != Some("Renamed") && Instant::now() < end {
        block(&mut b);
        std::thread::sleep(Duration::from_millis(20));
    }
    for f in [&user, &project] {
        let _ = std::fs::remove_file(f);
    }
    assert_eq!(
        program_name(&b).as_deref(),
        Some("Renamed"),
        "the project's library plays"
    );
}

/// With a library, the restore loads the `library_program` slot under presets saved without a
/// program. Those base loads go through the recording queue and must not replace the saved sound.
#[test]
fn presets_saved_without_a_program_survive_the_restores_own_loads() {
    use crate::loader::LoadJob;
    use nord_core::cbin::{OrganPresetDecoded, SectionPreset};
    let file = two_program_backup("proj-presets");
    let off = |p: &mut NdMatrix1Plugin| {
        let params = std::sync::Arc::get_mut(&mut p.params).expect("sole owner");
        params.library_program = IntParam::new("p", 0, IntRange::Linear { min: 0, max: 512 });
    };
    let mut a = plugin(LibrarySource::Path(file.clone()));
    off(&mut a);
    initialize(&mut a);
    let mut organ = OrganPresetDecoded::default();
    organ.drawbars_a = [0, 0, 8, 8, 0, 0, 3, 0, 0];
    a.load_tx
        .push(LoadJob::Preset {
            preset: Box::new(SectionPreset::Organ(Box::new(organ))),
            single: None,
        })
        .unwrap();
    block(&mut a);
    let blob = save(&a);

    // The slot Off (an Unload under the presets), and a slot with a program.
    for slot_off in [true, false] {
        let mut b = plugin(LibrarySource::Path(file.clone()));
        if slot_off {
            off(&mut b);
        }
        restore(&b, &blob);
        initialize(&mut b);
        assert_eq!(b.engine.organ_a.drawbars, [0, 0, 8, 8, 0, 0, 3, 0, 0]);
        let sound = b.params.library_state.sound().expect("kept");
        assert_eq!(sound.presets.len(), 1, "slot off: {slot_off}");
        assert!(sound.program.is_none(), "slot off: {slot_off}");
    }
    let _ = std::fs::remove_file(&file);
}
