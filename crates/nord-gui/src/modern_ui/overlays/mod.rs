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

use crate::file_picker::PickPoll;
use crate::library::BackupLibraryState;
use crate::modern_ui::state::{ModernUiState, PickTarget};
use crate::os_update_panel::OsUpdatePanel;
use egui::Color32;
use std::path::Path;
use std::time::Duration;

/// Applies a firmware / OS updater path (cleaning quotes/whitespace) and shows validation feedback.
pub(crate) fn apply_firmware_path(
    raw: &str,
    modern: &mut ModernUiState,
    os_update: &mut OsUpdatePanel,
    now: f64,
) {
    let cleaned = crate::clipboard::clean_pasted_path(raw);
    modern.firmware_path_input = cleaned.clone();
    os_update.use_file(&cleaned);
    let msg = os_update
        .message()
        .unwrap_or("Firmware file checked")
        .to_string();
    modern.show_toast(msg, now);
}

/// Opens a primary Sound Bank (`.ns4b` or bundle), clears extra merged banks, and persists it.
pub(crate) fn apply_primary_bank_path(
    path: &Path,
    modern: &mut ModernUiState,
    library: &mut BackupLibraryState,
    now: f64,
) {
    let cleaned = crate::clipboard::clean_pasted_path(&path.display().to_string());
    let path = Path::new(&cleaned);
    modern.bank_path_input = cleaned.clone();
    match library.open_backup_path(path) {
        Ok(()) => {
            modern.extra_bank_paths.clear();
            if modern.persist_paths {
                crate::modern_ui::persist::persist_library_path(path);
            }
            modern.show_toast("Sound Bank (.ns4b) loaded & saved!", now);
        }
        Err(e) => modern.show_toast(format!("Error: {e}"), now),
    }
}

/// Merges a `.ns4b` bank or bundle into the catalog (becomes primary if none was open).
pub(crate) fn apply_merge_bank_path(
    path: &Path,
    modern: &mut ModernUiState,
    library: &mut BackupLibraryState,
    now: f64,
) {
    let label = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("bank")
        .to_string();
    match library.add_backup_path(path) {
        Ok(report) => {
            let all: Vec<String> = library
                .bank_paths()
                .into_iter()
                .map(|b| b.display().to_string())
                .collect();
            if let Some(first) = all.first() {
                modern.bank_path_input = first.clone();
                if modern.persist_paths {
                    crate::modern_ui::persist::persist_library_path(Path::new(first));
                }
            }
            modern.extra_bank_paths = all.into_iter().skip(1).collect();
            modern.show_toast(report.summary(&label), now);
        }
        Err(e) => modern.show_toast(format!("Error: {e}"), now),
    }
}

/// Polls any off-thread native file dialog in `modern.pending_pick` and applies its result.
pub(crate) fn poll_pending_file_pick(
    ctx: &egui::Context,
    modern: &mut ModernUiState,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
    now: f64,
) {
    let Some((target, pick)) = modern.pending_pick.as_ref() else {
        return;
    };
    let target = *target;
    match pick.poll() {
        PickPoll::Pending => {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        PickPoll::Done(chosen) => {
            modern.pending_pick = None;
            if let Some(path) = chosen {
                match target {
                    PickTarget::Firmware => {
                        apply_firmware_path(&path.display().to_string(), modern, os_update, now);
                    }
                    PickTarget::PrimaryBank => {
                        apply_primary_bank_path(&path, modern, library, now);
                    }
                    PickTarget::MergeBank => {
                        apply_merge_bank_path(&path, modern, library, now);
                    }
                }
            }
        }
    }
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
    use crate::file_picker::PendingPick;
    use crate::panel::Stage4PanelState;
    use std::path::PathBuf;
    use std::time::Instant;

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

    #[test]
    fn poll_pending_file_pick_applies_result_and_clears_slot() {
        let ctx = egui::Context::default();
        let mut modern = ModernUiState::new(true);
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);

        modern.pending_pick = Some((
            PickTarget::Firmware,
            PendingPick::spawn_with(|| Some(PathBuf::from("/missing/NordOS.exe"))).expect("thread"),
        ));

        let start = Instant::now();
        while modern.pending_pick.is_some() && start.elapsed() < Duration::from_secs(5) {
            poll_pending_file_pick(&ctx, &mut modern, &mut library, &mut os_update, 1.0);
            std::thread::sleep(Duration::from_millis(2));
        }

        assert!(modern.pending_pick.is_none());
        assert_eq!(modern.firmware_path_input, "/missing/NordOS.exe");
        assert!(modern.active_toast(1.5).is_some());
    }

    /// Regression guard for #919: Modern UI overlays must never invoke `rfd` dialogs
    /// synchronously on the DAW host's UI thread; all native dialogs go through `PendingPick`.
    #[test]
    fn modern_ui_overlays_never_call_rfd_synchronously() {
        let forbidden = concat!("rfd::", "FileDialog");
        for (name, src) in [
            ("mod.rs", include_str!("mod.rs")),
            ("setup.rs", include_str!("setup.rs")),
            ("settings.rs", include_str!("settings.rs")),
            ("browser.rs", include_str!("browser.rs")),
        ] {
            let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
            assert!(
                !prod.contains(forbidden),
                "{name} must not call {forbidden} directly on the UI thread"
            );
        }
    }
}
