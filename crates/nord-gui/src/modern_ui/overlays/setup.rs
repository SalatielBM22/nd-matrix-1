//! Auto-opening First-Run Quick Setup Wizard overlay (Firmware, Sound Bank, Audio/MIDI).

use super::paint_backdrop;
#[cfg(feature = "picker")]
use super::{pick_bank_file, pick_firmware_file};
use crate::audio::{audio_devices, AudioHandle};
use crate::library::BackupLibraryState;
use crate::modern_ui::state::ModernUiState;
use crate::modern_ui::theme::{self, dim_accent, ACCENT_FX, ACCENT_PIANO, TEXT_MUTED};
use crate::modern_ui::widgets::{close_icon_button, gradient_primary_button, m1_badge};
use crate::os_update_panel::OsUpdatePanel;
use egui::{CornerRadius, Stroke, Ui, Vec2};
use std::path::Path;

pub fn render_setup_wizard(
    ctx: &egui::Context,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
) {
    if !modern.setup_wizard_open {
        return;
    }
    let fw_ok = os_update.is_loaded();
    let bank_ok = library.archive.is_some();
    if paint_backdrop(ctx, "modern_setup_bg", 210, fw_ok) {
        modern.setup_wizard_open = false;
        return;
    }

    let now = ctx.input(|i| i.time);
    let mut open = modern.setup_wizard_open;
    egui::Window::new("Welcome to ND Matrix 1")
        .id(egui::Id::new("modern_setup_wizard"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .default_size(Vec2::new(620.0, 380.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                m1_badge(ui, 24.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Welcome to ND Matrix 1").size(13.0).strong());
                    ui.label(
                        egui::RichText::new(
                            "One-time setup · Saved automatically for future launches",
                        )
                        .size(9.5)
                        .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if fw_ok && close_icon_button(ui).clicked() {
                        open = false;
                    }
                });
            });
            ui.separator();

            // Unified Drag & Drop hint
            egui::Frame::NONE
                .fill(dim_accent(ACCENT_PIANO, 16))
                .stroke(Stroke::new(1.0_f32, dim_accent(ACCENT_PIANO, 110)))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Drop your Firmware updater (.exe/.dmg/.bin) or .ns4b Bank anywhere on this window",
                            )
                            .size(10.5)
                            .strong()
                            .color(ACCENT_PIANO),
                        );
                        ui.label(
                            egui::RichText::new(
                                "ND Matrix 1 auto-detects each file and remembers it on future launches.",
                            )
                            .size(9.5)
                            .color(theme::text_secondary()),
                        );
                    });
                });

            ui.add_space(6.0);

            // Step 1: Firmware (Required)
            step_card(ui, "1", fw_ok, |ui| {
                ui.label(
                    egui::RichText::new(if fw_ok {
                        "1. Firmware / OS Updater  [Loaded]"
                    } else {
                        "1. Load Firmware / OS Updater  [Required]"
                    })
                    .size(11.0)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Required for Organ, Piano, Synth & Effects DSP tables. Extracted locally.",
                    )
                    .size(9.5)
                    .color(theme::text_secondary()),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(
                        egui::TextEdit::singleline(&mut modern.firmware_path_input)
                            .hint_text("Paste path or drop OS updater file...")
                            .margin(egui::Margin::symmetric(10, 6))
                            .desired_width(285.0),
                    );
                    #[cfg(feature = "picker")]
                    if gradient_primary_button(ui, "Select File...", 104.0, 26.0).clicked() {
                        if let Some(p) = pick_firmware_file() {
                            let s = p.display().to_string();
                            modern.firmware_path_input = s.clone();
                            os_update.use_file(&s);
                            modern.show_toast("Firmware file checked", now);
                        }
                    }
                    if ui
                        .add_sized(
                            [60.0, 26.0],
                            egui::Button::new(
                                egui::RichText::new("Load").size(10.5).color(theme::text_primary()),
                            )
                            .fill(theme::bg_surface_2())
                            .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                            .corner_radius(CornerRadius::same(5)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        let p = modern.firmware_path_input.clone();
                        os_update.use_file(&p);
                        modern.show_toast("Firmware path checked", now);
                    }
                });
            });

            // Step 2: Sound Bank (.ns4b)
            step_card(ui, "2", bank_ok, |ui| {
                ui.label(
                    egui::RichText::new(if bank_ok {
                        "2. Sound Bank (.ns4b)  [Loaded]"
                    } else {
                        "2. Load Sound Bank (.ns4b)  [Recommended]"
                    })
                    .size(11.0)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Unlocks Piano samples, Sample Synth & Factory Programs.",
                    )
                    .size(9.5)
                    .color(theme::text_secondary()),
                );
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add(
                        egui::TextEdit::singleline(&mut modern.bank_path_input)
                            .hint_text("Paste path or drop .ns4b Sound Bank...")
                            .margin(egui::Margin::symmetric(10, 6))
                            .desired_width(285.0),
                    );
                    #[cfg(feature = "picker")]
                    if ui
                        .add_sized(
                            [104.0, 26.0],
                            egui::Button::new(
                                egui::RichText::new("Select .ns4b...")
                                    .size(10.5)
                                    .color(theme::text_primary()),
                            )
                            .fill(theme::bg_surface_2())
                            .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                            .corner_radius(CornerRadius::same(5)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        if let Some(p) = pick_bank_file() {
                            modern.bank_path_input = p.display().to_string();
                            match library.open_backup_path(&p) {
                                Ok(()) => {
                                    crate::modern_ui::persist::persist_library_path(&p);
                                    modern.show_toast("Sound Bank (.ns4b) loaded & saved!", now);
                                }
                                Err(e) => modern.show_toast(format!("Error: {e}"), now),
                            }
                        }
                    }
                    if ui
                        .add_sized(
                            [60.0, 26.0],
                            egui::Button::new(
                                egui::RichText::new("Load").size(10.5).color(theme::text_primary()),
                            )
                            .fill(theme::bg_surface_2())
                            .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                            .corner_radius(CornerRadius::same(5)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        let p = modern.bank_path_input.trim().trim_matches('"');
                        match library.open_backup_path(Path::new(p)) {
                            Ok(()) => {
                                crate::modern_ui::persist::persist_library_path(Path::new(p));
                                modern.show_toast("Sound Bank (.ns4b) loaded & saved!", now);
                            }
                            Err(e) => modern.show_toast(format!("Error: {e}"), now),
                        }
                    }
                });
            });

            // Step 3: Independent Audio Output Device (#739)
            step_card(ui, "3", true, |ui| {
                ui.label(
                    egui::RichText::new("3. Audio Output Device  [Independent of OS Default]")
                        .size(11.0)
                        .strong(),
                );
                if let Some(devs) = audio.audio_devices() {
                    if let Some(chosen) =
                        audio_devices::show_selector(ui, "wizard_audio_dev", devs)
                    {
                        modern.show_toast(format!("Audio output set to {chosen}"), now);
                    }
                } else {
                    ui.label(
                        egui::RichText::new("Managed by DAW host (plugin mode).")
                            .size(9.5)
                            .color(theme::text_secondary()),
                    );
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Explore UI without Audio")
                                .size(10.5)
                                .color(TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(fw_ok, |ui| {
                        if gradient_primary_button(ui, "Start Playing", 120.0, 28.0).clicked() {
                            open = false;
                        }
                    });
                });
            });
        });
    modern.setup_wizard_open = open;
}

fn step_card(ui: &mut Ui, num: &str, done: bool, body: impl FnOnce(&mut Ui)) {
    let border = if done {
        dim_accent(ACCENT_FX, 140)
    } else {
        theme::border_subtle()
    };
    egui::Frame::NONE
        .fill(theme::bg_inset())
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 9))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_top(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), egui::Sense::hover());
                let c = rect.center();
                let (bg, fg, txt) = if done {
                    (dim_accent(ACCENT_FX, 45), ACCENT_FX, "OK")
                } else {
                    (theme::bg_surface_2(), theme::text_secondary(), num)
                };
                ui.painter().circle(
                    c,
                    11.5,
                    bg,
                    Stroke::new(
                        1.2_f32,
                        if done {
                            ACCENT_FX
                        } else {
                            theme::border_subtle()
                        },
                    ),
                );
                ui.painter().text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    txt,
                    egui::FontId::proportional(if done { 8.5 } else { 11.0 }),
                    fg,
                );
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    body(ui);
                });
            });
        });
    ui.add_space(5.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_wizard_renders_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut modern = ModernUiState::new(false);
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_setup_wizard(ctx, &mut modern, &audio, &mut library, &mut os_update);
        });
    }
}
