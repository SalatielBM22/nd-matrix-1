//! Shared drag-and-drop handler for both standalone `nd-matrix-1` and DAW plugin editors.

use crate::audio::{AudioCommand, AudioHandle};
use crate::file_picker;
use crate::library::BackupLibraryState;
use crate::modern_ui::overlays::{apply_firmware_path, apply_merge_bank_path};
use crate::modern_ui::state::ModernUiState;
use crate::modern_ui::theme::{dim_accent, ACCENT_PIANO};
use crate::os_update_panel::OsUpdatePanel;
use crate::panel::Stage4PanelState;
use egui::{Align2, Color32, CornerRadius, FontId, Order, Stroke, Vec2};
use std::path::Path;

/// Handles files dropped onto the window (`.ns4b`/bundles, `.npno`, `.sfz`, `.nsmp4`, `.ns4p`, and OS
/// updates `.exe`/`.dmg`/`.bin`/`.zip`) and paints a subtle drop hint while hovering files.
pub fn handle_dropped_files(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
) {
    let now = ctx.input(|i| i.time);
    let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
    if hovering {
        paint_drop_hint(ctx);
    }

    let dropped = ctx.input(|i| i.raw.dropped_files.clone());
    for file in dropped {
        if let Some(path) = &file.path {
            handle_dropped_path(path, state, modern, audio, library, os_update, now);
        } else if let Some(bytes) = &file.bytes {
            library.load_dropped_bytes(&file.name, bytes);
        }
    }
}

fn handle_dropped_path(
    path: &Path,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
    now: f64,
) {
    super::layer_ops::sync_load_targets(&modern.kb, library);
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase);
    match ext.as_deref() {
        Some(e) if file_picker::is_library_ext(e) => {
            apply_merge_bank_path(path, modern, library, now);
        }
        Some("npno") | Some("sfz") => {
            library.request_piano_file(path.to_path_buf(), library.piano_slot_b);
            modern.show_toast("Loading Piano...", now);
        }
        Some("nsmp4") => {
            library.request_sample_file(path.to_path_buf(), library.synth_layer_idx);
            modern.show_toast("Loading Sample (.nsmp4)...", now);
        }
        Some("ns4p") => {
            if let Ok(bytes) = std::fs::read(path) {
                let stem = path.file_stem().and_then(|s| s.to_str());
                load_program_from_bytes(&bytes, stem, state, modern, audio, now);
            } else {
                modern.show_toast("Error: could not read .ns4p file", now);
            }
        }
        Some("exe") | Some("dmg") | Some("bin") | Some("zip") => {
            let s = path.display().to_string();
            apply_firmware_path(&s, modern, os_update, now);
        }
        _ => {}
    }
}

fn load_program_from_bytes(
    bytes: &[u8],
    title_override: Option<&str>,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    now: f64,
) {
    let decoded = nord_core::cbin::CbinFile::parse(bytes)
        .and_then(|cbin| nord_core::cbin::ProgramDecoded::from_cbin_file(&cbin));
    match decoded {
        Ok(mut prog) => {
            if let Some(title) = title_override {
                if !title.is_empty() {
                    prog.name = title.to_string();
                }
            }
            let name = prog.name.clone();
            // A sample decode requested before this drop must not land after the program.
            state.program_ui.recall_seq = crate::panel::ui_state::next_order();
            state.apply_program(&prog);
            audio.send_command(AudioCommand::LoadProgram(Box::new(prog)));
            modern.show_toast(format!("Loaded program: {name}"), now);
        }
        Err(e) => {
            modern.show_toast(format!("Invalid .ns4p program: {e:?}"), now);
        }
    }
}

fn paint_drop_hint(ctx: &egui::Context) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("ndm1_drop_overlay"))
        .fixed_pos(screen.min)
        .order(Order::Tooltip)
        .interactable(false)
        .show(ctx, |ui| {
            let p = ui.painter();
            p.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(6, 10, 18, 160));
            let box_rect = screen.shrink2(Vec2::splat(24.0));
            p.rect(
                box_rect,
                CornerRadius::same(12),
                dim_accent(ACCENT_PIANO, 24),
                Stroke::new(2.0_f32, ACCENT_PIANO),
                egui::StrokeKind::Inside,
            );
            p.text(
                screen.center(),
                Align2::CENTER_CENTER,
                "Drop Firmware updater or Sound Bank (.ns4b / .ns4pbundle) to load",
                FontId::proportional(15.0),
                Color32::WHITE,
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::support::build_synthetic_zip_stored;

    fn temp_path(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("ndm1-drop-{}-{name}", std::process::id()))
    }

    #[test]
    fn dropped_ns4b_opens_library_and_invalid_firmware_sets_toast() {
        let bank = temp_path("test.ns4b");
        let bytes = build_synthetic_zip_stored(&[
            ("Program/Bank A/11 Lead Test.ns4p", b"dummy"),
            ("Program/Bank A/12 Pad Test.ns4p", b"dummy"),
        ]);
        std::fs::write(&bank, bytes).unwrap();
        let bad_fw = temp_path("bad.exe");
        std::fs::write(&bad_fw, b"not-a-nord-os").unwrap();

        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        modern.persist_paths = false;
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);

        let raw = egui::RawInput {
            dropped_files: vec![
                egui::DroppedFile {
                    path: Some(bank.clone()),
                    ..Default::default()
                },
                egui::DroppedFile {
                    path: Some(bad_fw.clone()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            handle_dropped_files(
                ctx,
                &mut state,
                &mut modern,
                &audio,
                &mut library,
                &mut os_update,
            );
        });

        assert_eq!(library.programs.len(), 2);
        assert_eq!(modern.bank_path_input, bank.display().to_string());
        assert_eq!(modern.firmware_path_input, bad_fw.display().to_string());
        assert!(modern.toast.is_some());

        let _ = std::fs::remove_file(&bank);
        let _ = std::fs::remove_file(&bad_fw);
    }

    #[test]
    fn a_dropped_program_supersedes_a_sample_decode_requested_before_it() {
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        modern.persist_paths = false;
        // sample tickets are stamps of the same counter
        let ticket = crate::panel::ui_state::next_order();
        let bytes = nord_core::cbin::ProgramDecoded::default()
            .to_cbin_file(0, 0)
            .expect("to_cbin_file")
            .to_bytes();
        load_program_from_bytes(&bytes, None, &mut state, &mut modern, &audio, 0.0);
        assert!(
            ticket < state.program_ui.recall_seq,
            "the earlier decode is older than the drop"
        );
        let after = crate::panel::ui_state::next_order();
        assert!(
            after > state.program_ui.recall_seq,
            "a later request stays valid"
        );
    }
}
