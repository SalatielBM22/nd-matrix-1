//! Keeps the host project in step with the editor's Library tab (D264, issue #669): the
//! `.ns4b` the user opened and the program they loaded become the project's saved library path
//! and `library_program`, and a library that cannot be found is said so in the tab.

use super::draw::EditorState;
use crate::params::Stage4Params;
use nih_plug::prelude::*;
use nord_gui::library::BackupLibraryState;

/// `library_program` value of flat location `slot` (0 is Off, so the location plus one).
pub(super) fn program_value(slot: u16) -> i32 {
    i32::from(slot) + 1
}

/// Runs once per editor frame, on the GUI thread.
pub(super) fn sync(st: &mut EditorState, params: &Stage4Params, setter: &ParamSetter) {
    follow(st, params);
    record_banks(&mut st.library, params);
    if let Some(value) = record(&mut st.library, &mut st.recorded_rev, params) {
        setter.begin_set_parameter(&params.library_program);
        setter.set_parameter(&params.library_program, value);
        setter.end_set_parameter(&params.library_program);
    }
}

/// Saves the banks picked by hand with the project (TD-21). Call after the panel's commands
/// were pumped, so a program sent in the same frame does not drop them.
pub(super) fn record_banks(library: &mut BackupLibraryState, params: &Stage4Params) {
    let picked = library.take_picked_banks();
    if picked.iter().all(Option::is_none) {
        return;
    }
    params.library_state.record(|sound| {
        for (kept, new) in sound.banks.iter_mut().zip(picked) {
            if new.is_some() {
                *kept = new;
            }
        }
    });
}

/// Opens the project's library once it is known: the host restores the project after the editor
/// was created, on the user's saved library.
pub(super) fn follow(st: &mut EditorState, params: &Stage4Params) {
    let project = params.library_state.path();
    if project == st.followed {
        return;
    }
    st.followed = project;
    let Some(path) = st.followed.as_deref() else {
        return;
    };
    if st.library.backup_path.as_deref() == Some(path) || !path.is_file() {
        return;
    }
    match st.library.open_backup_path(path) {
        Ok(()) => super::prefs::merge_saved_banks(st),
        Err(err) => st.library.error_message = Some(err),
    }
    st.recorded_rev = st.library.layout_rev();
}

/// The state side of [`sync`]: returns the `library_program` value to set, if it changed.
///
/// The project takes the library's path only when the user changed the library here, so a
/// project whose own file is missing keeps its path.
pub(super) fn record(
    library: &mut BackupLibraryState,
    recorded_rev: &mut u32,
    params: &Stage4Params,
) -> Option<i32> {
    let state = &params.library_state;
    if library.layout_rev() != *recorded_rev {
        *recorded_rev = library.layout_rev();
        if let Some(path) = library.backup_path.as_deref() {
            if state.path().as_deref() != Some(path) {
                state.remember(path);
                state.set_status(crate::library_state::LibraryStatus::Ready);
            }
        }
    }
    if library.error_message.is_none() && !library.status_message.starts_with("Program") {
        library.error_message = state.status().message();
    }
    let value = program_value(library.take_loaded_slot()?);
    (params.library_program.value() != value).then_some(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auto_library::support::two_program_backup;
    use crate::library_state::LibraryStatus;

    #[test]
    fn the_opened_backup_becomes_the_projects_library() {
        let file = two_program_backup("sync-open");
        let params = Stage4Params::default();
        let mut library = BackupLibraryState::new();
        library.open_backup_path(&file).expect("opens");
        assert_eq!(record(&mut library, &mut 0, &params), None);
        let _ = std::fs::remove_file(&file);
        assert_eq!(params.library_state.path(), Some(file));
    }

    #[test]
    fn a_missing_library_is_shown_in_the_tab_and_a_location_is_a_one_based_value() {
        let params = Stage4Params::default();
        params
            .library_state
            .set_status(LibraryStatus::Missing("/Volumes/X/f.ns4b".into()));
        let mut library = BackupLibraryState::new();
        library.status_message.clear();
        record(&mut library, &mut 0, &params);
        let msg = library.error_message.clone().expect("shown");
        assert!(msg.starts_with("library not found: /Volumes/X/f.ns4b"));
        assert_eq!(program_value(0), 1, "A:11");
        assert_eq!(program_value(511), 512, "H:88");
    }

    #[test]
    fn nothing_picked_records_no_sound() {
        let params = Stage4Params::default();
        record_banks(&mut BackupLibraryState::new(), &params);
        assert_eq!(params.library_state.sound(), None);
    }

    #[test]
    fn a_project_restored_after_the_editor_opened_keeps_its_library() {
        let user = two_program_backup("sync-user");
        let project = two_program_backup("sync-project");
        let params = Stage4Params::default();
        let (notes, _rx) = crate::editor::notes::note_queue(8);
        let (loads, _loads_rx) = crate::loader::load_queue(8);
        let mut st = EditorState::with_library(
            std::sync::Arc::new(crate::editor::index::ParamIndex::new(&params)),
            notes,
            loads,
            Default::default(),
            Some(user.clone()),
        );
        record(&mut st.library, &mut st.recorded_rev, &params);
        assert_eq!(params.library_state.path(), None, "opening is not a choice");

        params.library_state.remember(&project);
        follow(&mut st, &params);
        record(&mut st.library, &mut st.recorded_rev, &params);
        assert_eq!(st.library.backup_path.as_deref(), Some(project.as_path()));
        assert_eq!(
            params.library_state.path().as_deref(),
            Some(project.as_path())
        );

        let missing = project.with_extension("gone.ns4b");
        params.library_state.remember(&missing);
        follow(&mut st, &params);
        record(&mut st.library, &mut st.recorded_rev, &params);
        assert_eq!(params.library_state.path(), Some(missing));
        for f in [user, project] {
            let _ = std::fs::remove_file(f);
        }
    }
}
