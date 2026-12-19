//! Piano engine bay (Sky): category, timbre, KBD touch, string/pedal resonance, soft release.

use super::{
    bay_card, focus_layer_button, sound_pill_button_reserved, sub_panel, zone_and_flags_strip,
};
use crate::audio::{AudioCommand, AudioHandle, PianoEdit};
use crate::library::BackupLibraryState;
use crate::modern_ui::fx_focus::piano_fx_press;
use crate::modern_ui::state::{BrowserScope, ModernUiState, SettingsTab};
use crate::modern_ui::theme::{
    ACCENT_FX, ACCENT_PIANO, BG_SURFACE_2, BORDER_STRONG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::modern_ui::widgets::{
    chip_button, gradient_primary_button, music_note_badge, power_button, vertical_fader,
};
use crate::modern_ui::zones::Section;
use crate::panel::Stage4PanelState;
use egui::{CornerRadius, Stroke, Ui};
use nord_core::piano::{PianoCategory, PianoTimbre, VelocityTouch};

pub fn render_piano_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &BackupLibraryState,
) {
    let bank_loaded = library.archive.is_some() || state.loaded_piano_name.is_some();
    bay_card(ui, ACCENT_PIANO, |ui| {
        let mut section_on = state.piano_a_active || state.piano_b_active;
        ui.horizontal(|ui| {
            if power_button(ui, &mut section_on, ACCENT_PIANO).clicked() {
                state.piano_a_active = section_on;
                if !section_on {
                    state.piano_b_active = false;
                }
                audio.send_command(AudioCommand::SetLayerActive(2, state.piano_a_active));
                audio.send_command(AudioCommand::SetLayerActive(3, state.piano_b_active));
            }
            ui.label(
                egui::RichText::new("PIANO")
                    .size(10.5)
                    .strong()
                    .color(ACCENT_PIANO),
            );
            let pname = state
                .loaded_piano_name
                .as_deref()
                .unwrap_or("No Piano Sample Loaded");
            if sound_pill_button_reserved(ui, pname, ACCENT_PIANO, 60.0) {
                modern.browser_open = true;
                modern.browser_scope = BrowserScope::Piano;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if chip_button(ui, "FX", state.fx_focus == 1, ACCENT_FX).clicked() {
                    crate::modern_ui::fx_modes::leave_modes_and_send(state, audio);
                    let b_active = state.piano_b_active;
                    piano_fx_press(&mut state.fx_focus, &mut state.fx_ui.piano_b, b_active);
                }
                let piano_solo = (state.piano_a_active || state.piano_b_active)
                    && !state.organ_a_active
                    && !state.organ_b_active
                    && !state.synth_a_active
                    && !state.synth_b_active
                    && !state.synth_c_active;
                if chip_button(ui, "S", piano_solo, ACCENT_PIANO)
                    .on_hover_text("Solo Piano section")
                    .clicked()
                {
                    let solo_on = !piano_solo;
                    state.piano_a_active = true;
                    state.organ_a_active = !solo_on;
                    state.synth_a_active = !solo_on;
                    audio.send_command(AudioCommand::SetLayerActive(0, state.organ_a_active));
                    audio.send_command(AudioCommand::SetLayerActive(2, state.piano_a_active));
                    audio.send_command(AudioCommand::SetLayerActive(4, state.synth_a_active));
                }
            });
        });
        ui.separator();

        if !(state.piano_a_active || state.piano_b_active) && bank_loaded {
            ui.multiply_opacity(0.42);
        }

        if !bank_loaded {
            // Clear inline empty state matching the HTML mockup's centered card + gradient CTA
            ui.vertical_centered(|ui| {
                ui.add_space(48.0);
                music_note_badge(ui, ACCENT_PIANO);
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("Piano Library Not Loaded")
                        .size(14.5)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Load a .ns4b Sound Bank to unlock Grand, Upright\n& Electric Pianos. Organ & Synth work right away.",
                    )
                    .size(11.0)
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(14.0);
                ui.allocate_ui_with_layout(
                    egui::Vec2::new(236.0, 30.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if gradient_primary_button(ui, "Load .ns4b Bank...", 136.0, 28.0).clicked() {
                            modern.settings_open = true;
                            modern.settings_tab = SettingsTab::Library;
                        }
                        if ui
                            .add_sized(
                                [92.0, 28.0],
                                egui::Button::new(
                                    egui::RichText::new("Quick Setup")
                                        .size(11.0)
                                        .color(TEXT_PRIMARY),
                                )
                                .fill(BG_SURFACE_2)
                                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                .corner_radius(CornerRadius::same(6)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            modern.setup_wizard_open = true;
                        }
                    },
                );
            });
            return;
        }

        ui.horizontal_top(|ui| {
            // Layer Strip
            ui.vertical(|ui| {
                ui.set_width(68.0);
                ui.horizontal(|ui| {
                    ui.add_space(7.0);
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.vertical(|ui| {
                        let foc = modern.kb.focus(Section::Piano) == 0;
                        if focus_layer_button(ui, "A", state.piano_a_active, foc, ACCENT_PIANO)
                            .clicked()
                            && modern
                                .kb
                                .click_layer(Section::Piano, 0, state.piano_a_active)
                        {
                            state.piano_a_active = !state.piano_a_active;
                            audio.send_command(AudioCommand::SetLayerActive(
                                2,
                                state.piano_a_active,
                            ));
                        }
                        if vertical_fader(ui, &mut state.piano_a_level, ACCENT_PIANO, 164.0) {
                            audio.send_command(AudioCommand::SetPianoLevel(state.piano_a_level));
                            modern.dirty = true;
                        }
                    });
                    ui.vertical(|ui| {
                        let foc = modern.kb.focus(Section::Piano) == 1;
                        if focus_layer_button(ui, "B", state.piano_b_active, foc, ACCENT_PIANO)
                            .clicked()
                            && modern
                                .kb
                                .click_layer(Section::Piano, 1, state.piano_b_active)
                        {
                            state.piano_b_active = !state.piano_b_active;
                            audio.send_command(AudioCommand::SetLayerActive(
                                3,
                                state.piano_b_active,
                            ));
                        }
                        if vertical_fader(ui, &mut state.piano_b_level, ACCENT_PIANO, 164.0) {
                            audio.send_command(AudioCommand::SetPianoBLevel(state.piano_b_level));
                            modern.dirty = true;
                        }
                    });
                });
                let focus = modern.kb.focus(Section::Piano) as u8;
                let mut zones = modern.kb.zones(Section::Piano);
                let mut aux = modern.kb.aux(Section::Piano);
                let (oct_chg, flags_chg) = zone_and_flags_strip(
                    ui,
                    ACCENT_PIANO,
                    &mut state.piano_octave,
                    &mut modern.piano_sus,
                    &mut modern.piano_pb,
                    &mut aux,
                    &mut zones,
                    state.split_active,
                );
                if oct_chg {
                    audio.send_command(AudioCommand::Piano(PianoEdit::OctaveShift {
                        layer: 0,
                        octaves: state.piano_octave,
                    }));
                    modern.dirty = true;
                }
                if flags_chg {
                    modern.kb.set_zones(Section::Piano, zones);
                    modern.kb.set_aux(Section::Piano, aux);
                    audio.send_command(AudioCommand::Piano(PianoEdit::Zone {
                        layer: focus,
                        leds: zones,
                    }));
                    audio.send_command(AudioCommand::Piano(PianoEdit::Sustped(modern.piano_sus)));
                    audio.send_command(AudioCommand::Piano(PianoEdit::Pstick(modern.piano_pb)));
                    audio.send_command(AudioCommand::Piano(PianoEdit::AuxKb {
                        layer: focus,
                        on: aux,
                    }));
                    modern.dirty = true;
                }
            });

            // Piano Controls
            ui.vertical(|ui| {
                sub_panel(ui, |ui| {
                    ui.label(
                        egui::RichText::new("CATEGORY")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (lbl, cat) in [
                            ("Grand", PianoCategory::Grand),
                            ("Upright", PianoCategory::Upright),
                            ("Electric", PianoCategory::Electric),
                            ("Clav/Hps", PianoCategory::Clav),
                            ("Digital", PianoCategory::Digital),
                            ("Layer", PianoCategory::Misc),
                        ] {
                            if chip_button(ui, lbl, state.piano_cat == cat, ACCENT_PIANO).clicked()
                            {
                                state.piano_cat = cat;
                                audio.send_command(AudioCommand::SetPianoCategory(cat));
                                modern.dirty = true;
                            }
                        }
                    });
                });

                sub_panel(ui, |ui| {
                    ui.label(
                        egui::RichText::new("ACOUSTICS")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal_wrapped(|ui| {
                        let mut chg = false;
                        if chip_button(ui, "String Res", state.string_res, ACCENT_PIANO).clicked() {
                            state.string_res = !state.string_res;
                            chg = true;
                        }
                        if chip_button(ui, "Soft Rel", modern.piano_soft_rel, ACCENT_PIANO)
                            .clicked()
                        {
                            modern.piano_soft_rel = !modern.piano_soft_rel;
                            audio.send_command(AudioCommand::Piano(PianoEdit::SoftRelease {
                                layer: 0,
                                on: modern.piano_soft_rel,
                            }));
                            modern.dirty = true;
                        }
                        if chip_button(ui, "Pedal Noise", state.pedal_noise, ACCENT_PIANO).clicked()
                        {
                            state.pedal_noise = !state.pedal_noise;
                            chg = true;
                        }
                        if chg {
                            audio.send_command(AudioCommand::SetPianoAcoustics {
                                string_res: state.string_res,
                                pedal_noise: state.pedal_noise,
                            });
                            modern.dirty = true;
                        }
                    });
                });

                sub_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("KB TOUCH")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        for (lbl, t) in [
                            ("Light", VelocityTouch::Light),
                            ("Normal", VelocityTouch::Medium),
                            ("Heavy", VelocityTouch::Heavy),
                        ] {
                            if chip_button(ui, lbl, state.piano_touch == t, ACCENT_PIANO).clicked()
                            {
                                state.piano_touch = t;
                                audio.send_command(AudioCommand::SetPianoTouch(t));
                                modern.dirty = true;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("DYN COMP")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        for lvl in 0..=3u8 {
                            let lbl = ["Off", "1", "2", "3"][lvl as usize];
                            if chip_button(ui, lbl, modern.piano_dyn_comp == lvl, ACCENT_PIANO)
                                .clicked()
                            {
                                modern.piano_dyn_comp = lvl;
                                audio.send_command(AudioCommand::Piano(PianoEdit::DynComp {
                                    layer: 0,
                                    amount: lvl,
                                }));
                                modern.dirty = true;
                            }
                        }
                        ui.label(
                            egui::RichText::new("UNI")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        for lvl in 0..=3u8 {
                            let lbl = ["Off", "1", "2", "3"][lvl as usize];
                            if chip_button(ui, lbl, modern.piano_unison == lvl, ACCENT_PIANO)
                                .clicked()
                            {
                                modern.piano_unison = lvl;
                                audio.send_command(AudioCommand::Piano(PianoEdit::Unison {
                                    layer: 0,
                                    amount: lvl,
                                }));
                                modern.dirty = true;
                            }
                        }
                    });
                });

                sub_panel(ui, |ui| {
                    ui.label(
                        egui::RichText::new("TIMBRE VOICING")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (lbl, tim) in [
                            ("Neutral", PianoTimbre::Off),
                            ("Soft", PianoTimbre::Soft),
                            ("Mid", PianoTimbre::Mid),
                            ("Bright", PianoTimbre::Bright),
                            ("Dyno 1", PianoTimbre::Dyno1),
                            ("Dyno 2", PianoTimbre::Dyno2),
                        ] {
                            if chip_button(ui, lbl, state.piano_timbre == tim, ACCENT_PIANO)
                                .clicked()
                            {
                                state.piano_timbre = tim;
                                audio.send_command(AudioCommand::SetPianoTimbre(tim));
                                modern.dirty = true;
                            }
                        }
                    });
                });
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piano_bay_renders_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let library = BackupLibraryState::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_piano_bay(ui, &mut state, &mut modern, &audio, &library);
            });
        });
    }
}
