//! In-window Save / Create Preset modal overlay.

use super::paint_backdrop;
use crate::modern_ui::state::ModernUiState;
use crate::modern_ui::theme::{self, ACCENT_PIANO, TEXT_MUTED};
use crate::modern_ui::widgets::{close_icon_button, gradient_primary_button, modern_select};
use crate::panel::Stage4PanelState;
use egui::{CornerRadius, Stroke, Vec2};

pub fn render_save_modal(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
) {
    if !modern.save_modal_open {
        return;
    }
    if paint_backdrop(ctx, "modern_save_bg", 175, true) {
        modern.save_modal_open = false;
        return;
    }
    let now = ctx.input(|i| i.time);
    let mut open = modern.save_modal_open;
    egui::Window::new("Save / Create Preset")
        .id(egui::Id::new("modern_save_modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .default_size(Vec2::new(430.0, 270.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let heading = if let Some(id) = &modern.save_target_id {
                    format!("Save / Edit Preset ({id})")
                } else {
                    "Save / Create Preset".to_string()
                };
                ui.label(egui::RichText::new(heading).size(12.5).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if close_icon_button(ui).clicked() {
                        open = false;
                    }
                });
            });
            ui.separator();
            ui.label(
                egui::RichText::new("PRESET NAME")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.add(
                egui::TextEdit::singleline(&mut modern.save_name)
                    .hint_text("e.g. Velvet Grand & Analog Pad")
                    .margin(egui::Margin::symmetric(10, 6))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("BANK")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    const BANKS: [&str; 4] = [
                        "User Library",
                        "Bank A · Stage",
                        "Bank B · Electric",
                        "Bank C · Synth",
                    ];
                    let mut bank_idx = BANKS
                        .iter()
                        .position(|b| *b == modern.save_bank)
                        .unwrap_or(0);
                    let opts: Vec<(&str, usize)> =
                        BANKS.iter().enumerate().map(|(i, s)| (*s, i)).collect();
                    if modern_select(
                        ui,
                        "modern_save_bank_sel",
                        &mut bank_idx,
                        &opts,
                        192.0,
                        ACCENT_PIANO,
                    ) {
                        modern.save_bank = BANKS[bank_idx].to_string();
                    }
                });
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("CATEGORY")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    const CATS: [&str; 6] = [
                        "Split / Layer",
                        "Acoustic Piano",
                        "Electric Piano",
                        "B3 Organ",
                        "Synth Pad",
                        "Bass",
                    ];
                    let mut cat_idx = CATS
                        .iter()
                        .position(|c| *c == modern.save_category)
                        .unwrap_or(0);
                    let opts: Vec<(&str, usize)> =
                        CATS.iter().enumerate().map(|(i, s)| (*s, i)).collect();
                    if modern_select(
                        ui,
                        "modern_save_cat_sel",
                        &mut cat_idx,
                        &opts,
                        192.0,
                        ACCENT_PIANO,
                    ) {
                        modern.save_category = CATS[cat_idx].to_string();
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("NOTES")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.add(
                egui::TextEdit::multiline(&mut modern.save_notes)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            if modern.save_target_id.is_some() {
                ui.add_space(4.0);
                ui.checkbox(
                    &mut modern.save_overwrite_sound,
                    "Overwrite saved sound with current panel",
                )
                .on_hover_text(
                    "Uncheck to rename or change bank/category/notes without replacing the preset's saved sound.",
                );
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add_sized(
                        [76.0, 26.0],
                        egui::Button::new(
                            egui::RichText::new("Cancel")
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
                    open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(target_id) = modern.save_target_id.clone() {
                        let save_lbl = if modern.save_overwrite_sound {
                            format!("Overwrite {target_id}")
                        } else {
                            format!("Update {target_id}")
                        };
                        if gradient_primary_button(ui, &save_lbl, 126.0, 26.0).clicked() {
                            if modern.save_overwrite_sound {
                                if let Some(name) = modern.overwrite_user_preset(
                                    &target_id,
                                    state.organ_drawbars,
                                    state.synth_cutoff,
                                    state.synth_resonance,
                                ) {
                                    state.prog_id = target_id.clone();
                                    state.prog_title = name;
                                    modern.browser_selected = Some(target_id.clone());
                                    modern.show_toast(format!("Updated preset {target_id}"), now);
                                    open = false;
                                }
                            } else if let Some(name) = modern.update_user_preset_metadata(&target_id)
                            {
                                if state.prog_id == target_id {
                                    state.prog_title = name;
                                }
                                modern.show_toast(format!("Updated preset {target_id}"), now);
                                open = false;
                            }
                        }
                        if ui
                            .add_sized(
                                [96.0, 26.0],
                                egui::Button::new(
                                    egui::RichText::new("Save as New")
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
                            let id = modern.save_new_user_preset(
                                state.organ_drawbars,
                                state.synth_cutoff,
                                state.synth_resonance,
                            );
                            state.prog_id = id.clone();
                            state.prog_title = modern.user_presets[0].name.clone();
                            modern.show_toast(format!("Saved new preset {id}"), now);
                            open = false;
                        }
                    } else if gradient_primary_button(ui, "Save as New Preset", 136.0, 26.0)
                        .clicked()
                    {
                        let id = modern.save_new_user_preset(
                            state.organ_drawbars,
                            state.synth_cutoff,
                            state.synth_resonance,
                        );
                        state.prog_id = id.clone();
                        state.prog_title = modern.user_presets[0].name.clone();
                        modern.show_toast(format!("Saved new preset {id}"), now);
                        open = false;
                    }
                });
            });
        });
    modern.save_modal_open = open;
}

/// Renders the 10-Section Settings Sidebar (Library & Firmware, Audio #739, System, Sound,
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_modal_renders_cleanly() {
        let ctx = egui::Context::default();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        modern.save_modal_open = true;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_save_modal(ctx, &mut state, &mut modern);
        });
        modern.save_target_id = Some("U:01".to_string());
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_save_modal(ctx, &mut state, &mut modern);
        });
    }
}
