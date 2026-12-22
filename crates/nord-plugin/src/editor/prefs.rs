//! What the editor remembers between sessions (issue #767): theme, layout, text size, favorites,
//! user presets, merged banks and the window size, in the app's `modern_ui.json`. A plugin has
//! no dependable exit hook, so each change is written once no drag is in progress.

use super::draw::{EditorState, DEFAULT_SIZE};
use nih_plug::params::persist::PersistentField;
use nih_plug_egui::egui::Context;
use nih_plug_egui::EguiState;
use nord_gui::modern_ui::{persist, shared_prefs};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The user's `modern_ui.json`; `None` under test, which never reads or writes it.
pub(super) fn user_prefs_path() -> Option<PathBuf> {
    (!cfg!(test)).then(persist::default_prefs_path).flatten()
}

/// Merges the saved extra banks into the open library. Alone, one of them would become the
/// project's library, so nothing happens without an open one.
pub(super) fn merge_saved_banks(st: &mut EditorState) {
    if !st.modern.auto_load_banks || st.library.archive.is_none() {
        return;
    }
    for bank in persist::saved_extra_banks(&st.modern) {
        if let Err(err) = st.library.add_backup_path(&bank) {
            st.library.error_message = Some(err);
        }
    }
}

/// Gives a new instance the size the user last chose. The host restores a project's own size
/// after the editor was created, so a saved project still wins.
pub(super) fn restore_window(egui_state: &Arc<EguiState>, path: &Path) {
    if egui_state.size() != DEFAULT_SIZE {
        return;
    }
    if let Some((w, h)) = shared_prefs::stored_plugin_window(path) {
        if let Some(size) = Arc::into_inner(EguiState::from_size(w, h)) {
            PersistentField::set(egui_state, size);
        }
    }
}

/// Loads the saved preferences into `st` and saves later changes to `path`.
pub(super) fn restore(st: &mut EditorState, path: PathBuf) {
    if let Some(prefs) = persist::load_from(&path) {
        persist::apply(&prefs, &mut st.modern);
    }
    merge_saved_banks(st);
    st.saved = persist::snapshot(&st.modern, None);
    st.prefs_path = Some(path);
}

/// Saves what changed since the last save. A failed write is not repeated until the next change.
pub(super) fn save(st: &mut EditorState, ctx: &Context, egui_state: &EguiState) {
    // Nothing changes without input, so an idle editor does not copy the lists to compare them.
    if ctx.input(|i| i.pointer.any_down() || i.events.is_empty()) {
        return;
    }
    write_changes(st, egui_state);
}

fn write_changes(st: &mut EditorState, egui_state: &EguiState) {
    let Some(path) = &st.prefs_path else {
        return;
    };
    // Only the corner handle counts: a size the host restored is not the user's choice.
    if std::mem::take(&mut st.resized) {
        let _ = shared_prefs::store_plugin_window(path, egui_state.size());
    }
    let now = persist::snapshot(&st.modern, None);
    if now == st.saved || st.failed.as_ref() == Some(&now) {
        return;
    }
    match shared_prefs::store_changes(path, &st.saved, &now) {
        Ok((merged, renumbered)) => {
            // Take in what other instances saved, so the next comparison starts from the file.
            persist::apply_lists(&merged, &mut st.modern);
            // What is selected follows a preset that got another id.
            for (was, is) in &renumbered {
                follow_renumbering(st, was, is);
            }
            st.saved = persist::snapshot(&st.modern, None);
            st.failed = None;
        }
        Err(_) => st.failed = Some(now),
    }
}

/// Moves what points at a user preset to its new id: the selection, the preset being saved and
/// the active program.
fn follow_renumbering(st: &mut EditorState, was: &str, is: &str) {
    for chosen in [
        &mut st.modern.browser_selected,
        &mut st.modern.save_target_id,
    ] {
        if chosen.as_deref() == Some(was) {
            *chosen = Some(is.to_string());
        }
    }
    if st.panel.prog_id == was {
        st.panel.prog_id = is.to_string();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::notes::note_queue;
    use nord_gui::modern_ui::state::LayoutMode;

    fn state() -> EditorState {
        let params = crate::params::Stage4Params::default();
        let (notes, _rx) = note_queue(8);
        let (loads, _loads_rx) = crate::loader::load_queue(8);
        EditorState::with_library(
            Arc::new(crate::editor::index::ParamIndex::new(&params)),
            notes,
            loads,
            Arc::default(),
            None,
        )
    }

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir()
            .join(format!("ndm1-plugin-{name}-{}", std::process::id()))
            .join("modern_ui.json")
    }

    #[test]
    fn a_reopened_editor_gets_the_saved_preferences() {
        let path = temp("reopen");
        let size = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let mut first = state();
        restore(&mut first, path.clone());
        write_changes(&mut first, &size);
        assert!(!path.exists(), "nothing changed, nothing written");

        first.modern.light_mode = true;
        first.modern.layout = LayoutMode::Stacked;
        first.modern.toggle_favorite("A:14");
        write_changes(&mut first, &size);

        let mut second = state();
        restore(&mut second, path.clone());
        assert!(second.modern.light_mode);
        assert_eq!(second.modern.layout, LayoutMode::Stacked);
        assert!(second.modern.is_favorite("A:14"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_resized_window_is_the_size_of_the_next_instance() {
        let path = temp("resize");
        let mut st = state();
        restore(&mut st, path.clone());
        write_changes(&mut st, &EguiState::from_size(900, 700));
        assert!(!path.exists(), "a size the host restored is not saved");
        st.resized = true;
        write_changes(&mut st, &EguiState::from_size(1500, 940));

        let fresh = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        restore_window(&fresh, &path);
        assert_eq!(fresh.size(), (1500, 940));
        let project = EguiState::from_size(900, 700);
        restore_window(&project, &path);
        assert_eq!(project.size(), (900, 700), "a project's size is kept");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn saved_extra_banks_merge_into_an_open_library_only() {
        let extra = crate::auto_library::support::two_program_backup("prefs-extra");
        let path = temp("banks");
        let mut app = state().modern;
        app.extra_bank_paths = vec![extra.display().to_string()];
        persist::save_to(&path, &persist::snapshot(&app, None)).unwrap();

        let mut empty = state();
        restore(&mut empty, path.clone());
        assert!(empty.library.archive.is_none());

        let primary = crate::auto_library::support::two_program_backup("prefs-primary");
        let mut open = state();
        open.library.open_backup_path(&primary).unwrap();
        restore(&mut open, path.clone());
        assert_eq!(open.library.bank_paths().len(), 2);
        for f in [extra, primary] {
            let _ = std::fs::remove_file(f);
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_renumbered_preset_stays_the_active_one() {
        let path = temp("renumber");
        let size = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let (mut a, mut b) = (state(), state());
        restore(&mut a, path.clone());
        restore(&mut b, path.clone());
        // Different names: two identical presets would be one.
        for (st, name) in [(&mut a, "One"), (&mut b, "Two")] {
            st.modern.save_name = name.into();
            let id = st.modern.save_new_user_preset([8; 9], 0.5, 0.2);
            st.panel.prog_id = id;
            write_changes(st, &size);
        }
        assert_eq!(a.panel.prog_id, "U:01");
        assert_eq!(b.panel.prog_id, "U:02");
        assert_eq!(b.modern.browser_selected.as_deref(), Some("U:02"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
