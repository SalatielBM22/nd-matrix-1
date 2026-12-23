//! The plugin's egui editor (Phase 6b B11, bean `ns4-hud1`).
//!
//! It draws the same front panel as the standalone app by calling the shared
//! `nord_gui::panel::render_stage4_panel`. The panel talks to the world through
//! `AudioCommand`s; here they are received on the GUI thread by a [`sink::ParamSink`], which
//! turns them into host parameter writes (automation-visible) and queues keybed MIDI for
//! `process()` through a lock-free [`notes`] queue. The editor never touches the engine.
//!
//! | File | Role |
//! |---|---|
//! | `draw.rs` | one frame: top bar, baked panel fitted to the window, resize handle, sink pump |
//! | `top_bar.rs` | `OPEN .NS4B` / `DEBUG` / `? HELP` pills (open the Library, Diagnostics and Setup Guide tabs) |
//! | `stretch_notice.rs` | bar shown while Windows stretches the window (blurry) |
//! | `sink.rs` | `PanelSink` trait and `ParamSink` |
//! | `map.rs`, `map_area.rs` | `AudioCommand` to `ParamWrite` mapping |
//! | `probe.rs` | one command per mapping arm; derives the mapped families |
//! | `coverage.rs` | live / passive / dimmed classification of the inventory |
//! | `menu_table.rs`, `map_settings.rs` | menu item <-> host parameter table, write side |
//! | `readback.rs`, `readback_menu.rs` | host parameter values to panel and menu state |
//! | `readback_modern.rs` | host parameter values to the state only the Modern UI keeps |
//! | `notes.rs` | bounded SPSC keybed queue and its engine dispatch |
//! | `index.rs`, `write.rs` | parameter lookup and the host writer |
//!
//! Spec: `docs/specs/daw-plugin.md`, guide: `docs/plugin-editor.md`.

pub mod coverage;
#[cfg(test)]
mod dialog_tests;
pub mod draw;
mod idle_probe;
#[cfg(test)]
mod idle_repaint_tests;
pub mod index;
#[cfg(test)]
mod library_open_tests;
mod library_sync;
pub mod map;
mod map_area;
mod map_fx;
mod map_fx_legacy;
mod map_pattern;
mod map_program;
mod map_settings;
mod map_synth;
pub mod menu_table;
pub mod menu_ui_only;
#[cfg(test)]
mod modern_coverage_tests;
#[cfg(test)]
mod modern_render_tests;
pub mod notes;
mod prefs;
pub mod probe;
pub mod readback;
pub mod readback_menu;
pub mod readback_modern;
#[cfg(test)]
mod section_edit_tests;
pub mod sharing_bake;
pub mod sink;
mod stretch_notice;
/// The vendored editor's scale and size rules (issue #994), with their tests: CI only tests
/// workspace crates.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../vendor/nih_plug_egui/src/dpi.rs"]
mod vendored_dpi;
pub mod write;

use crate::params::Stage4Params;
use draw::{draw_editor, EditorState};
use index::ParamIndex;
use nih_plug::prelude::Editor;
use nih_plug_egui::{create_egui_editor, EguiState};
use std::sync::Arc;
use write::GuiParamWriter;

/// Persistent editor window state with the default size.
pub fn default_editor_state() -> Arc<EguiState> {
    EguiState::from_size(draw::DEFAULT_SIZE.0, draw::DEFAULT_SIZE.1)
}

/// Build the editor for `params`; keybed events go to `notes`, loads to `loads`.
pub fn create(
    params: Arc<Stage4Params>,
    notes: notes::NoteSender,
    loads: crate::loader::LoadSender,
    telemetry: Arc<nord_core::engine::TelemetryCell>,
) -> Option<Box<dyn Editor>> {
    create_with_meter(params, notes, loads, telemetry, Arc::default())
}

/// [`create`] with the output level meter the plugin's `process()` writes (issue #968).
pub fn create_with_meter(
    params: Arc<Stage4Params>,
    notes: notes::NoteSender,
    loads: crate::loader::LoadSender,
    telemetry: Arc<nord_core::engine::TelemetryCell>,
    meter: Arc<nord_gui::audio::AudioMeter>,
) -> Option<Box<dyn Editor>> {
    let egui_state = params.editor_state.clone();
    if let Some(path) = prefs::user_prefs_path() {
        prefs::restore_window(&egui_state, &path);
    }
    // The index holds raw parameter pointers; the state below keeps `params` alive for as long
    // as the editor (and therefore the index) exists.
    // The index also tells the panel which groups a loaded program owns (`program_hold.rs`).
    let index = Arc::new(ParamIndex::new(params.as_ref()).with_program_hold(params.clone()));
    // The project's library first (D264), else the user's saved one.
    let library = params
        .library_state
        .path()
        .or_else(crate::auto_library::saved_library);
    let keep_alive = params;
    let mut st = EditorState::with_library(index, notes, loads, telemetry, library);
    st.handle.set_meter(meter);
    let size_state = egui_state.clone();
    create_egui_editor(
        egui_state,
        (st, keep_alive),
        |ctx, st| idle_probe::probe(&st.0).install(ctx),
        move |ctx, setter, st| {
            let index = st.0.index.clone();
            let writer = GuiParamWriter {
                ctx: setter.raw_context,
                index: &index,
            };
            draw_editor(ctx, &size_state, &mut st.0, writer);
            library_sync::sync(&mut st.0, &st.1, setter);
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug::prelude::Params;

    #[test]
    fn default_editor_state_has_the_default_size() {
        assert_eq!(default_editor_state().size(), draw::DEFAULT_SIZE);
    }

    #[test]
    fn editor_size_round_trips_through_the_plugin_state() {
        let saved = Stage4Params {
            editor_state: EguiState::from_size(900, 243),
            ..Default::default()
        };
        let fields = saved.serialize_fields();
        assert!(fields.contains_key("editor-state"));

        let fresh = Stage4Params::default();
        assert_eq!(fresh.editor_state.size(), draw::DEFAULT_SIZE);
        fresh.deserialize_fields(&fields);
        assert_eq!(fresh.editor_state.size(), (900, 243));
    }

    /// Guard: the vendored `nih_plug_egui` must still call the editor's update closure each frame
    /// (an edit once deleted that line and the editor drew nothing but black).
    #[test]
    fn vendored_egui_editor_still_calls_the_update_closure() {
        let src = include_str!("../../../../vendor/nih_plug_egui/src/editor.rs");
        assert!(src.contains("(update)(egui_ctx, &setter, &mut state.write());"));
    }

    #[test]
    fn create_returns_an_editor_for_default_params() {
        let params = Arc::new(Stage4Params::default());
        let (tx, _rx) = notes::note_queue(8);
        let (load_tx, _load_rx) = crate::loader::load_queue(4);
        assert!(create(params, tx, load_tx, Default::default()).is_some());
    }
}
