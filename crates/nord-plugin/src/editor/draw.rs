//! One editor frame: read-back from host parameters, Modern Pro-VST UI, resize handle, sink pump.
//!
//! Renders the same responsive Modern Pro-VST UI as the standalone `nd-matrix-1` app
//! (`nord_gui::modern_ui::render_modern_ui`). Edits flow through `AudioCommand`s into
//! [`ParamSink`], which forwards parameter writes to the DAW host, keybed MIDI to [`NoteSender`],
//! and sound/program loads to [`LoadSender`].

use super::coverage::Coverage;
use super::index::ParamIndex;
use super::notes::NoteSender;
use super::readback::sync_panel_from_params;
use super::sink::{pump, ParamSink};
use super::write::ParamWriter;
use crate::loader::LoadSender;
use crossbeam_channel::Receiver;
use nih_plug_egui::egui::{Area, Context, Id, Order, Pos2, Rect, Sense, Vec2};
use nih_plug_egui::resizable_window::paint_resize_corner;
use nih_plug_egui::EguiState;
use nord_core::engine::TelemetryCell;
use nord_gui::audio::{AudioCommand, AudioHandle};
use nord_gui::library::BackupLibraryState;
use nord_gui::modern_ui::persist::{self, ModernUiPrefs};
use nord_gui::modern_ui::{apply_modern_visuals, render_modern_ui, ModernUiState};
use nord_gui::os_update_panel::OsUpdatePanel;
use nord_gui::panel::Stage4PanelState;
use nord_gui::telemetry::TelemetryHandle;
use std::sync::Arc;

/// Default responsive Modern VST editor window size (2x2 console + performance footer).
pub const DEFAULT_SIZE: (u32, u32) = (1280, 820);
/// Smallest editor width the resize handle accepts (logical points).
pub const MIN_WIDTH: f32 = 720.0;
/// Smallest editor height the resize handle accepts (logical points).
pub const MIN_HEIGHT: f32 = 520.0;

/// Everything the editor keeps between frames (GUI thread only).
pub struct EditorState {
    pub panel: Stage4PanelState,
    pub modern: ModernUiState,
    pub handle: AudioHandle,
    pub rx: Receiver<AudioCommand>,
    pub index: Arc<ParamIndex>,
    pub coverage: Coverage,
    pub notes: NoteSender,
    /// Panel commands dropped for lack of a host parameter.
    pub unmapped: u64,
    /// Where programs, sound banks and firmware options go (`loader.rs`).
    pub loads: LoadSender,
    /// The `.ns4b` browser and async decoder shared with the standalone app.
    pub library: BackupLibraryState,
    /// The OS update / firmware loader panel (shared with Modern UI Setup & Settings).
    pub os_update: OsUpdatePanel,
    /// Where the editor's preferences are saved (`prefs.rs`); `None` in tests.
    pub(super) prefs_path: Option<std::path::PathBuf>,
    /// The preferences last written to (or read from) `prefs_path`.
    pub(super) saved: ModernUiPrefs,
    /// The preferences whose write failed, so it is not repeated every frame.
    pub(super) failed: Option<ModernUiPrefs>,
    /// Whether the user dragged the resize handle since the size was last saved.
    pub(super) resized: bool,
    /// The project's library path the editor last followed (`library_sync.rs`).
    pub(super) followed: Option<std::path::PathBuf>,
    /// The library's `layout_rev` last written to the project.
    pub(super) recorded_rev: u32,
    /// Whether the user closed the blurry-window notice (`stretch_notice.rs`).
    pub(super) stretch_dismissed: bool,
    /// Whether `apply_modern_visuals` has been applied to the `egui::Context` yet.
    visuals_initialized: bool,
}

impl EditorState {
    /// The editor of a plugin in a host: opens on the user's saved library.
    pub fn new(
        index: Arc<ParamIndex>,
        notes: NoteSender,
        loads: LoadSender,
        telemetry: Arc<TelemetryCell>,
    ) -> Self {
        Self::with_library(
            index,
            notes,
            loads,
            telemetry,
            crate::auto_library::saved_library(),
        )
    }

    /// Like [`Self::new`] with the library to open given (tests and tools: `None` for an empty
    /// library, whatever the user saved).
    pub fn with_library(
        index: Arc<ParamIndex>,
        notes: NoteSender,
        loads: LoadSender,
        telemetry: Arc<TelemetryCell>,
        library: Option<std::path::PathBuf>,
    ) -> Self {
        let (mut handle, rx) = AudioHandle::new();
        // The plugin's engine publishes into this cell: the panel LEDs and lit keys read it.
        handle.telemetry = TelemetryHandle::from_cell(telemetry);
        let coverage = super::coverage::classify(&index);
        let env = (!cfg!(test))
            .then(|| std::env::var(crate::wave_tables::WAVE_TABLES_ENV).ok())
            .flatten();
        let cfg_path = (!cfg!(test))
            .then(nord_core::user_config::default_config_path)
            .flatten();
        let os_update = OsUpdatePanel::new(cfg_path, env.as_deref());
        // Never block a DAW plugin editor with the first-run modal wizard on open.
        let mut modern = ModernUiState::new(true);
        modern.setup_wizard_open = false;
        modern.persist_paths = !cfg!(test);
        // Ctrl+S / Ctrl+K / Ctrl+Plus belong to the DAW, not to the editor window.
        modern.app_shortcuts = false;
        let lib = plugin_library(library);
        if !lib.path_input.is_empty() {
            modern.bank_path_input = lib.path_input.clone();
        }
        let saved = persist::snapshot(&modern, None);
        let mut st = Self {
            panel: Stage4PanelState::default(),
            modern,
            handle,
            rx,
            index,
            coverage,
            notes,
            unmapped: 0,
            loads,
            library: lib,
            os_update,
            prefs_path: None,
            saved,
            failed: None,
            resized: false,
            followed: None,
            recorded_rev: 0,
            stretch_dismissed: false,
            visuals_initialized: false,
        };
        if let Some(path) = super::prefs::user_prefs_path() {
            super::prefs::restore(&mut st, path);
        }
        // What opened here is not the user's choice, so it is not written to the project.
        st.recorded_rev = st.library.layout_rev();
        st
    }
}

/// Opens the saved sound library (`ns4 library set`), or starts empty when `saved` is `None`.
pub(super) fn plugin_library(saved: Option<std::path::PathBuf>) -> BackupLibraryState {
    let mut library = BackupLibraryState::new();
    // The host parameters own envelopes, velocity and filter in the plugin (global, not per
    // layer): a sample loads audio only, its preset would overwrite the other layers' values.
    library.apply_sample_presets = false;
    library.path_input.clear();
    if let Some(path) = saved {
        match library.open_backup_path(&path) {
            Ok(()) => library.path_input = path.display().to_string(),
            Err(err) => library.error_message = Some(err),
        }
    }
    library
}

/// Free responsive window size target for the corner drag handle.
///
/// `pointer` and `origin` are egui points, which are `zoom` (the Modern UI text size) times
/// smaller than the host window's logical pixels, and so is `handle`; the result is in window
/// pixels. Ignoring `zoom` made the window jump to the wrong size on the first drag.
pub fn resize_target(pointer: Pos2, origin: Pos2, handle: f32, zoom: f32) -> (u32, u32) {
    let w = ((pointer.x - origin.x + 0.5 * handle) * zoom).max(MIN_WIDTH);
    let h = ((pointer.y - origin.y + 0.5 * handle) * zoom).max(MIN_HEIGHT);
    (w.round() as u32, h.round() as u32)
}

/// Drag handle in the bottom-right corner, in a foreground layer above the Modern UI.
/// Returns whether the user is dragging it.
fn resize_handle(ctx: &Context, egui_state: &EguiState, avail: Rect) -> bool {
    let handle = 18.0_f32;
    let mut dragged = false;
    Area::new(Id::new("nd-matrix-1-resize"))
        .order(Order::Foreground)
        .fixed_pos(avail.max - Vec2::splat(handle))
        .constrain(false)
        .show(ctx, |ui| {
            let (_rect, resp) = ui.allocate_exact_size(Vec2::splat(handle), Sense::drag());
            if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let zoom = ctx.zoom_factor();
                    egui_state.set_requested_size(resize_target(p, avail.min, handle, zoom));
                    dragged = true;
                }
            }
            paint_resize_corner(ui, &resp);
        });
    dragged
}

/// Lights the keybed keys the engine holds, so host MIDI shows on screen.
pub(super) fn light_held_keys(handle: &AudioHandle, panel: &mut Stage4PanelState) {
    let snap = handle.telemetry().latest();
    for (note, lit) in panel.midi_active_keys.iter_mut().enumerate() {
        *lit = snap.get().is_some_and(|t| t.note_held(note as u8));
    }
}

/// Draw one frame of the Modern UI editor and forward edits to `writer`.
pub fn draw_editor<W: ParamWriter>(
    ctx: &Context,
    egui_state: &EguiState,
    st: &mut EditorState,
    writer: W,
) {
    if !st.visuals_initialized {
        apply_modern_visuals(ctx);
        st.visuals_initialized = true;
    }
    sync_panel_from_params(&st.index, &mut st.panel);
    super::readback_modern::sync_modern_from_params(&st.index, &mut st.modern, &mut st.panel);
    let se = st.panel.program_ui.section_edit_active();
    st.panel.synth_ui.section_edit = se;
    st.panel.fx_ui.section_edit = se;
    light_held_keys(&st.handle, &mut st.panel);
    st.library.poll_results(&mut st.panel, &st.handle);

    let was_config_open = st.modern.settings_open || st.modern.setup_wizard_open;
    let was_fw_loaded = st.os_update.is_loaded();
    super::stretch_notice::show(ctx, egui_state.host_stretch(), &mut st.stretch_dismissed);
    render_modern_ui(
        ctx,
        &mut st.panel,
        &mut st.modern,
        &st.handle,
        &mut st.library,
        &mut st.os_update,
    );
    if (!was_fw_loaded && st.os_update.is_loaded())
        || (was_config_open && !st.modern.settings_open && !st.modern.setup_wizard_open)
    {
        // A newly chosen OS update file is installed once, off-thread (`wave_tables.rs`).
        crate::wave_tables::install_saved_in_background();
    }

    // Decode results and queued load requests arrive without input (D463).
    if st.library.is_busy() || !st.panel.program_ui.requests.is_empty() {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }

    st.resized |= resize_handle(ctx, egui_state, ctx.screen_rect());
    super::prefs::save(st, ctx, egui_state);

    let mut sink = ParamSink::new(writer, &st.notes).with_loads(&st.loads);
    pump(&st.rx, &mut sink);
    st.unmapped += sink.unmapped;
    if sink.dropped_loads > 0 {
        st.library.error_message = Some(
            "Load not applied: the plugin is not processing audio. Start playback and retry."
                .into(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::notes::note_queue;
    use crate::editor::sink::test_support::Recorder;
    use crate::params::Stage4Params;

    fn state() -> (
        Stage4Params,
        EditorState,
        crate::editor::notes::NoteReceiver,
    ) {
        let params = Stage4Params::default();
        let index = Arc::new(ParamIndex::new(&params));
        let (tx, rx) = note_queue(64);
        let (load_tx, load_rx) = crate::loader::load_queue(8);
        std::mem::forget(load_rx);
        (
            params,
            EditorState::with_library(index, tx, load_tx, Default::default(), None),
            rx,
        )
    }

    #[test]
    fn keys_the_engine_holds_light_up_in_the_editor() {
        let cell: Arc<TelemetryCell> = Default::default();
        let (_params, mut st, _rx) = state();
        st.handle.telemetry = TelemetryHandle::from_cell(cell.clone());
        let mut engine = nord_core::engine::Stage4Engine::new(48_000.0);
        engine.attach_telemetry(cell);

        light_held_keys(&st.handle, &mut st.panel);
        assert!(!st.panel.midi_active_keys[60], "nothing published yet");

        engine.handle_midi(nord_core::midi::MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        engine.publish_telemetry();
        light_held_keys(&st.handle, &mut st.panel);
        assert!(st.panel.midi_active_keys[60]);
        assert!(!st.panel.midi_active_keys[61]);
    }

    #[test]
    fn the_library_tab_starts_on_the_saved_library_or_empty() {
        let none = plugin_library(None);
        assert!(
            !none.apply_sample_presets,
            "samples load audio only in the plugin"
        );
        assert!(none.path_input.is_empty() && none.programs.is_empty());
        assert_eq!(none.error_message, None);

        let path = crate::auto_library::support::two_program_backup("editor");
        let saved = plugin_library(Some(path.clone()));
        assert_eq!(saved.path_input, path.display().to_string());
        assert_eq!(saved.programs.len(), 2);
        assert_eq!(saved.error_message, None);
        std::fs::remove_file(&path).ok();

        let missing = plugin_library(Some(path));
        assert!(missing.programs.is_empty());
        assert!(
            missing.error_message.is_some(),
            "a missing library is reported"
        );
    }

    #[test]
    fn resize_target_clamps_to_minimum_responsive_bounds() {
        assert_eq!(
            resize_target(Pos2::new(200.0, 200.0), Pos2::ZERO, 18.0, 1.0),
            (MIN_WIDTH as u32, MIN_HEIGHT as u32)
        );
        assert_eq!(
            resize_target(Pos2::new(1400.0, 900.0), Pos2::ZERO, 18.0, 1.0),
            (1409, 909)
        );
    }

    #[test]
    fn resize_target_converts_zoomed_points_to_window_pixels() {
        // At 125 % text size the screen is 1280 / 1.25 = 1024 points wide; dragging the handle
        // to the right edge must keep the 1280 px window, not shrink it to 1033.
        assert_eq!(
            resize_target(Pos2::new(1015.0, 656.0), Pos2::ZERO, 18.0, 1.25),
            (1280, 831)
        );
    }

    #[test]
    fn text_size_reaches_the_egui_context_and_persists() {
        let dir = std::env::temp_dir().join(format!("ndm1-plugin-scale-{}", std::process::id()));
        let path = dir.join("modern_ui.json");
        let (_params, mut st, _rx) = state();
        st.prefs_path = Some(path.clone());
        st.modern.ui_scale = 1.24;
        let ctx = Context::default();
        let egui_state = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let raw = nih_plug_egui::egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 820.0))),
            // Preferences are saved on input.
            events: vec![nih_plug_egui::egui::Event::PointerGone],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            draw_editor(ctx, &egui_state, &mut st, Recorder::default());
        });
        assert!((ctx.zoom_factor() - 1.24).abs() < 1e-4);
        assert_eq!(persist::load_from(&path).map(|p| p.ui_scale), Some(1.24));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn modern_ui_editor_renders_cleanly_at_default_and_compact_sizes() {
        let (_params, mut st, _rx) = state();
        let ctx = Context::default();
        for (w, h) in [DEFAULT_SIZE, (1600, 920), (760, 600)] {
            let egui_state = EguiState::from_size(w, h);
            let raw = nih_plug_egui::egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(w as f32, h as f32),
                )),
                ..Default::default()
            };
            let out = ctx.run(raw, |ctx| {
                draw_editor(ctx, &egui_state, &mut st, Recorder::default());
            });
            assert!(!out.shapes.is_empty());
        }
    }
}
