//! Window-level keyboard shortcuts of the Modern UI.
//!
//! Ctrl+K Preset Browser, Ctrl+S Save Preset, Ctrl+Plus / Ctrl+Minus / Ctrl+0 text size and Escape
//! (closes overlays). The Ctrl chords only act when [`ModernUiState::app_shortcuts`] is set: a DAW
//! plugin editor leaves them to the host.

use super::{ModernUiState, Stage4PanelState};

/// Smallest and largest text size (`ModernUiState::ui_scale`).
/// ASSUMED: UI range chosen by ear for legibility vs. fitting the 2x2 console, no hardware source.
pub const SCALE_RANGE: (f32, f32) = (0.85, 1.40);
/// Step of one text-size increase or decrease. ASSUMED: ~8 % feels like one font-size notch.
pub const SCALE_STEP: f32 = 0.08;

/// Applies this frame's shortcuts to `modern`.
pub fn handle(
    ctx: &egui::Context,
    state: &Stage4PanelState,
    modern: &mut ModernUiState,
    firmware_loaded: bool,
) {
    let (command, key) = ctx.input(|i| {
        let key = |k| i.key_pressed(k);
        (
            i.modifiers.command && modern.app_shortcuts,
            (
                key(egui::Key::K),
                key(egui::Key::S),
                key(egui::Key::Plus) || key(egui::Key::Equals),
                key(egui::Key::Minus),
                key(egui::Key::Num0),
                key(egui::Key::Escape),
            ),
        )
    });
    let (k, s, plus, minus, zero, escape) = key;
    if command && k {
        modern.browser_open = !modern.browser_open;
    }
    if command && s {
        modern.open_save_modal_for_current(&state.prog_id, &state.prog_title);
    }
    if command && plus {
        modern.ui_scale = (modern.ui_scale + SCALE_STEP).clamp(SCALE_RANGE.0, SCALE_RANGE.1);
    }
    if command && minus {
        modern.ui_scale = (modern.ui_scale - SCALE_STEP).clamp(SCALE_RANGE.0, SCALE_RANGE.1);
    }
    if command && zero {
        modern.ui_scale = 1.0;
    }
    if escape {
        modern.browser_open = false;
        modern.save_modal_open = false;
        modern.settings_open = false;
        if firmware_loaded {
            modern.setup_wizard_open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: egui::Key, app_shortcuts: bool) -> ModernUiState {
        let mut modern = ModernUiState::new(true);
        modern.app_shortcuts = app_shortcuts;
        let state = Stage4PanelState::default();
        let ctx = egui::Context::default();
        let raw = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            }],
            modifiers: egui::Modifiers::COMMAND,
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| handle(ctx, &state, &mut modern, true));
        modern
    }

    #[test]
    fn ctrl_chords_act_in_the_standalone_app() {
        assert!(press(egui::Key::K, true).browser_open);
        assert!(press(egui::Key::S, true).save_modal_open);
        assert!((press(egui::Key::Plus, true).ui_scale - 1.08).abs() < 1e-5);
        assert!((press(egui::Key::Minus, true).ui_scale - 0.92).abs() < 1e-5);
    }

    #[test]
    fn ctrl_chords_are_left_to_the_daw_in_a_plugin_editor() {
        // Ctrl+S in a DAW saves the project; it must not open the Save modal over the editor.
        for key in [
            egui::Key::K,
            egui::Key::S,
            egui::Key::Plus,
            egui::Key::Minus,
        ] {
            let m = press(key, false);
            assert!(!m.browser_open && !m.save_modal_open, "{key:?}");
            assert!((m.ui_scale - 1.0).abs() < 1e-6, "{key:?}");
        }
    }
}
