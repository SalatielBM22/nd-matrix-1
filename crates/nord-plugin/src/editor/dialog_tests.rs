//! Verifies that the Modern UI overlays (Settings, Preset Browser, Save Modal) render cleanly
//! inside the DAW plugin editor window and that library starts empty when none is configured.

use super::draw::{draw_editor, EditorState, DEFAULT_SIZE};
use super::index::ParamIndex;
use super::notes::note_queue;
use super::sink::test_support::Recorder;
use crate::loader::{load_queue, LoadReceiver};
use crate::params::Stage4Params;
use nih_plug_egui::{egui, EguiState};
use std::sync::Arc;

pub(super) fn editor() -> (EditorState, LoadReceiver) {
    let params = Arc::new(Stage4Params::default());
    let index = Arc::new(ParamIndex::new(params.as_ref()).with_program_hold(params));
    let (tx, _notes) = note_queue(8);
    let (load_tx, load_rx) = load_queue(8);
    (
        EditorState::with_library(index, tx, load_tx, Default::default(), None),
        load_rx,
    )
}

pub(super) fn frame(ctx: &egui::Context, st: &mut EditorState) -> egui::FullOutput {
    let egui_state = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
    let size = egui::vec2(DEFAULT_SIZE.0 as f32, DEFAULT_SIZE.1 as f32);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    };
    ctx.run(input, |ctx| {
        draw_editor(ctx, &egui_state, st, Recorder::default())
    })
}

#[test]
fn settings_and_browser_overlays_render_inside_the_plugin_editor() {
    let (mut st, _rx) = editor();
    let ctx = egui::Context::default();
    let base = frame(&ctx, &mut st).shapes.len();

    st.modern.settings_open = true;
    let _ = frame(&ctx, &mut st);
    let with_settings = frame(&ctx, &mut st).shapes.len();
    assert!(with_settings > base, "Settings drawer drew nothing");

    st.modern.settings_open = false;
    st.modern.browser_open = true;
    let _ = frame(&ctx, &mut st);
    let with_browser = frame(&ctx, &mut st).shapes.len();
    assert!(with_browser > base, "Preset browser drew nothing");
}

#[test]
fn the_library_starts_empty_instead_of_guessing_a_backup_in_the_hosts_folder() {
    let (st, _rx) = editor();
    assert!(st.library.path_input.is_empty());
    assert!(st.library.archive.is_none());
}

#[test]
fn dropping_an_ns4b_onto_the_plugin_editor_opens_the_library() {
    let path = crate::auto_library::support::two_program_backup("plugin-drop");
    let (mut st, _rx) = editor();
    let ctx = egui::Context::default();
    let egui_state = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
    let size = egui::vec2(DEFAULT_SIZE.0 as f32, DEFAULT_SIZE.1 as f32);
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        dropped_files: vec![egui::DroppedFile {
            path: Some(path.clone()),
            ..Default::default()
        }],
        ..Default::default()
    };

    let _ = ctx.run(input, |ctx| {
        draw_editor(ctx, &egui_state, &mut st, Recorder::default())
    });

    assert_eq!(st.library.programs.len(), 2);
    assert_eq!(st.modern.bank_path_input, path.display().to_string());
    let _ = std::fs::remove_file(&path);
}
