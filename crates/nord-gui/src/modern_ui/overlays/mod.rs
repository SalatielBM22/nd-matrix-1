//! In-window overlays for the ND Matrix 1 Modern VST UI (zero OS pop-up windows):
//! 1. Preset Browser (Scope tabs, Search, Favorites, Programs/Pianos/Samples/User Presets)
//! 2. Save / Create Preset Modal
//! 3. 10-Section Settings Sidebar (wired to AudioDevices #739, MidiPorts, OsUpdatePanel, Library)
//! 4. Auto-Opening First-Run Quick Setup Wizard

mod browser;
mod save;
mod settings;
mod setup;

pub use browser::render_preset_browser;
pub use save::render_save_modal;
pub use settings::render_settings_drawer;
pub use setup::render_setup_wizard;

use egui::Color32;

#[cfg(feature = "picker")]
pub(super) fn pick_firmware_file() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select Stage 4 OS Update / Firmware File")
        .add_filter("OS Updater / Firmware", &["exe", "dmg", "bin", "zip"])
        .pick_file()
}

#[cfg(feature = "picker")]
pub(super) fn pick_bank_file() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select Sound Bank (.ns4b)")
        .add_filter("Sound Bank", &["ns4b"])
        .pick_file()
}

pub(super) fn paint_backdrop(
    ctx: &egui::Context,
    id: &str,
    alpha: u8,
    allow_click_close: bool,
) -> bool {
    let screen = ctx.screen_rect();
    let mut clicked_outside = false;
    egui::Area::new(egui::Id::new(id))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(6, 8, 13, alpha),
            );
            if allow_click_close && resp.clicked() {
                clicked_outside = true;
            }
        });
    clicked_outside
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioHandle;
    use crate::library::BackupLibraryState;
    use crate::modern_ui::state::ModernUiState;
    use crate::os_update_panel::OsUpdatePanel;
    use crate::panel::Stage4PanelState;

    #[test]
    fn all_overlays_render_cleanly_in_headless_egui() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(false);
        modern.browser_open = true;
        modern.save_modal_open = true;
        modern.settings_open = true;
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_preset_browser(ctx, &mut state, &mut modern, &audio, &mut library);
            render_save_modal(ctx, &mut state, &mut modern);
            render_settings_drawer(ctx, &mut modern, &audio, &mut library, &mut os_update);
            render_setup_wizard(ctx, &mut modern, &audio, &mut library, &mut os_update);
        });
    }
}
