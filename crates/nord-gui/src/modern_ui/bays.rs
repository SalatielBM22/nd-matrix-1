//! The 4 color-coded engine bays of the ND Matrix 1 Modern VST UI:
//! Organ (Amber), Piano (Sky), Synth (Violet with 3 sub-tabs), and Effects (Emerald).

use super::state::{BrowserScope, ModernUiState, SynthSubTab};
use super::theme::{
    dim_accent, ACCENT_FX, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, BG_INSET, BG_SURFACE,
    BG_SURFACE_2, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use super::widgets::{
    arc_knob, chip_button, drawbar_slider, gain_reduction_meter, power_button, synth_scope,
    vertical_fader,
};
use crate::audio::{
    AudioCommand, AudioHandle, FxEdit, FxFlag, FxFloat, OrganEdit, PianoEdit, SynthEdit,
    SynthParam, SynthTarget,
};
use crate::library::BackupLibraryState;
use crate::panel::Stage4PanelState;
use egui::{Color32, CornerRadius, Stroke, Ui, Vec2};
use nord_core::fx::{Mod1Type, Mod2Type, ReverbColor, ReverbModel};
use nord_core::organ::{OrganModel, RotarySpeed, ScannerMode};
use nord_core::piano::{PianoCategory, PianoTimbre, VelocityTouch};
use nord_core::synth::{FilterModel, SynthOscMode};
use nord_core::synth_types::{ArpMode, LfoDestination, LfoShape, NotePriority, VibratoMode};

const DRAWBAR_META: [(&str, bool); 9] = [
    ("16'", false),
    ("5 1/3'", false),
    ("8'", true),
    ("4'", true),
    ("2 2/3'", false),
    ("2'", true),
    ("1 3/5'", false),
    ("1 1/3'", false),
    ("1'", true),
];

fn module_card_frame(accent: Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(BG_SURFACE)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(egui::Margin::same(8))
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: dim_accent(accent, 18),
        })
}

fn sub_panel(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(11, 14, 20, 175))
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(7, 5))
        .show(ui, add_contents);
}

fn sound_pill_button(ui: &mut Ui, label: &str, accent: Color32) -> bool {
    let w = (ui.available_width() - 56.0).max(80.0);
    ui.add_sized(
        [w, 21.0],
        egui::Button::new(
            egui::RichText::new(format!("{label}  v"))
                .size(10.0)
                .color(TEXT_PRIMARY),
        )
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, dim_accent(accent, 90)))
        .corner_radius(CornerRadius::same(4)),
    )
    .clicked()
}

fn zone_and_flags_strip(
    ui: &mut Ui,
    accent: Color32,
    octave: &mut i8,
    sustped: &mut bool,
    pstick: &mut bool,
    aux: &mut bool,
    zones: &mut u8,
) -> (bool, bool) {
    let mut oct_changed = false;
    let mut flags_changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for z in 0..4u8 {
            let on = (*zones & (1 << z)) != 0;
            let fill = if on { accent } else { BG_INSET };
            let txt = if on {
                Color32::from_rgb(9, 11, 16)
            } else {
                TEXT_MUTED
            };
            if ui
                .add_sized(
                    [13.0, 14.0],
                    egui::Button::new(
                        egui::RichText::new(format!("{}", z + 1))
                            .size(8.0)
                            .strong()
                            .color(txt),
                    )
                    .fill(fill)
                    .stroke(Stroke::new(
                        1.0_f32,
                        if on { accent } else { BORDER_SUBTLE },
                    ))
                    .corner_radius(CornerRadius::same(2)),
                )
                .clicked()
            {
                *zones ^= 1 << z;
                flags_changed = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        for (lbl, flag) in [("Sus", sustped), ("PB", pstick), ("Aux", aux)] {
            if chip_button(ui, lbl, *flag, accent).clicked() {
                *flag = !*flag;
                flags_changed = true;
            }
        }
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if ui
            .add_sized([16.0, 16.0], egui::Button::new("-").fill(BG_SURFACE_2))
            .clicked()
        {
            *octave = (*octave - 1).clamp(-2, 2);
            oct_changed = true;
        }
        ui.label(
            egui::RichText::new(format!("{:+}", *octave))
                .size(9.0)
                .monospace()
                .color(TEXT_PRIMARY),
        );
        if ui
            .add_sized([16.0, 16.0], egui::Button::new("+").fill(BG_SURFACE_2))
            .clicked()
        {
            *octave = (*octave + 1).clamp(-2, 2);
            oct_changed = true;
        }
    });
    (oct_changed, flags_changed)
}

/// Renders Bay 1: Organ & Rotary Speaker (Amber accent).
pub fn render_organ_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let morph = modern.morph_assign_source.is_some();
    module_card_frame(ACCENT_ORGAN).show(ui, |ui| {
        let mut section_on = state.organ_a_active || state.organ_b_active;
        ui.horizontal(|ui| {
            if power_button(ui, &mut section_on, ACCENT_ORGAN).clicked() {
                state.organ_a_active = section_on;
                if !section_on {
                    state.organ_b_active = false;
                }
                audio.send_command(AudioCommand::SetLayerActive(0, state.organ_a_active));
                audio.send_command(AudioCommand::SetLayerActive(1, state.organ_b_active));
            }
            ui.label(
                egui::RichText::new("ORGAN")
                    .size(10.5)
                    .strong()
                    .color(ACCENT_ORGAN),
            );
            let preset_lbl = format!("{:?} Classic", state.organ_model);
            if sound_pill_button(ui, &preset_lbl, ACCENT_ORGAN) {
                modern.browser_open = true;
                modern.browser_scope = BrowserScope::Organ;
            }
            if chip_button(ui, "FX", state.fx_focus == 0, ACCENT_FX).clicked() {
                state.fx_focus = 0;
            }
        });
        ui.separator();

        ui.horizontal_top(|ui| {
            // Left Layer Strip
            ui.vertical(|ui| {
                ui.set_width(58.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        if chip_button(ui, "A", state.organ_a_active, ACCENT_ORGAN).clicked() {
                            state.organ_a_active = !state.organ_a_active;
                            audio.send_command(AudioCommand::SetLayerActive(
                                0,
                                state.organ_a_active,
                            ));
                        }
                        if vertical_fader(ui, &mut state.organ_a_level, ACCENT_ORGAN, 88.0) {
                            audio.send_command(AudioCommand::SetOrganLevel(state.organ_a_level));
                            modern.dirty = true;
                        }
                    });
                    ui.vertical(|ui| {
                        if chip_button(ui, "B", state.organ_b_active, ACCENT_ORGAN).clicked() {
                            state.organ_b_active = !state.organ_b_active;
                            audio.send_command(AudioCommand::SetLayerActive(
                                1,
                                state.organ_b_active,
                            ));
                        }
                        if vertical_fader(ui, &mut state.organ_b_level, ACCENT_ORGAN, 88.0) {
                            audio.send_command(AudioCommand::SetOrganBLevel(state.organ_b_level));
                            modern.dirty = true;
                        }
                    });
                });
                let (oct_chg, flags_chg) = zone_and_flags_strip(
                    ui,
                    ACCENT_ORGAN,
                    &mut state.organ_octave,
                    &mut modern.organ_sus,
                    &mut modern.organ_pb,
                    &mut modern.organ_aux,
                    &mut modern.organ_zones,
                );
                if oct_chg {
                    audio.send_command(AudioCommand::Organ(OrganEdit::Octave {
                        layer: 0,
                        shift: state.organ_octave,
                    }));
                    modern.dirty = true;
                }
                if flags_chg {
                    audio.send_command(AudioCommand::Organ(OrganEdit::Zone {
                        layer: 0,
                        leds: modern.organ_zones,
                    }));
                    audio.send_command(AudioCommand::Organ(OrganEdit::Sustped {
                        layer: 0,
                        on: modern.organ_sus,
                    }));
                    audio.send_command(AudioCommand::Organ(OrganEdit::Pstick {
                        layer: 0,
                        on: modern.organ_pb,
                    }));
                    audio.send_command(AudioCommand::Organ(OrganEdit::AuxKb {
                        layer: 0,
                        on: modern.organ_aux,
                    }));
                    modern.dirty = true;
                }
            });

            // Main Organ Controls
            ui.vertical(|ui| {
                // Model & Rotary
                sub_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("MODEL")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        let models = [
                            ("B3", OrganModel::B3, false),
                            ("B3 Bass", OrganModel::B3, true),
                            ("Vox", OrganModel::Vox, false),
                            ("Farf", OrganModel::Farfisa, false),
                            ("Pipe 1", OrganModel::Pipe1, false),
                            ("Pipe 2", OrganModel::Pipe2, false),
                        ];
                        for (name, m, bass) in models {
                            let act = state.organ_model == m && state.organ_ui.b3_bass == bass;
                            if chip_button(ui, name, act, ACCENT_ORGAN).clicked() {
                                state.organ_model = m;
                                state.organ_ui.b3_bass = bass;
                                audio.send_command(AudioCommand::Organ(OrganEdit::Model {
                                    model: m,
                                    b3_bass: bass,
                                }));
                                modern.dirty = true;
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("ROTARY")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        for (lbl, spd, stop) in [
                            ("Slow", RotarySpeed::Slow, false),
                            ("Fast", RotarySpeed::Fast, false),
                            ("Stop", RotarySpeed::Slow, true),
                        ] {
                            let act =
                                state.rotary_stop == stop && (stop || state.rotary_speed == spd);
                            if chip_button(ui, lbl, act, ACCENT_ORGAN).clicked() {
                                state.rotary_speed = spd;
                                state.rotary_stop = stop;
                                audio.send_command(AudioCommand::Organ(OrganEdit::Rotary {
                                    fast: spd == RotarySpeed::Fast,
                                    stop_mode: stop,
                                }));
                                modern.dirty = true;
                            }
                        }
                        if chip_button(ui, "Close", state.organ_ui.close_mic, ACCENT_ORGAN)
                            .clicked()
                        {
                            state.organ_ui.close_mic = !state.organ_ui.close_mic;
                            audio.send_command(AudioCommand::Organ(OrganEdit::CloseMic(
                                state.organ_ui.close_mic,
                            )));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if arc_knob(
                                ui,
                                "Drive",
                                &mut state.rotary_drive,
                                0.0,
                                1.0,
                                0.25,
                                "%",
                                ACCENT_ORGAN,
                                24.0,
                                morph,
                            ) {
                                audio
                                    .send_command(AudioCommand::SetRotaryDrive(state.rotary_drive));
                                modern.dirty = true;
                            }
                        });
                    });
                });

                // 9 Harmonic Drawbars
                sub_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("HARMONIC DRAWBARS")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if chip_button(ui, "Sync", false, ACCENT_ORGAN).clicked() {
                                audio.send_command(AudioCommand::Organ(OrganEdit::SyncPreset));
                            }
                            if chip_button(
                                ui,
                                if state.organ_ui.drawbar_live {
                                    "Live"
                                } else {
                                    "Preset"
                                },
                                state.organ_ui.drawbar_live,
                                ACCENT_ORGAN,
                            )
                            .clicked()
                            {
                                state.organ_ui.drawbar_live = !state.organ_ui.drawbar_live;
                                audio.send_command(AudioCommand::Organ(OrganEdit::DrawbarLive(
                                    state.organ_ui.drawbar_live,
                                )));
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let mut changed = false;
                        for (i, (foot, is_w)) in DRAWBAR_META.iter().enumerate() {
                            if drawbar_slider(ui, &mut state.organ_drawbars[i], foot, *is_w, 72.0) {
                                changed = true;
                            }
                        }
                        if changed {
                            audio.send_command(AudioCommand::SetDrawbars(state.organ_drawbars));
                            modern.dirty = true;
                        }
                    });
                });

                // Vib/Chorus & Percussion
                sub_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("VIB/CHOR")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        if chip_button(ui, "On", state.scanner_on, ACCENT_ORGAN).clicked() {
                            state.scanner_on = !state.scanner_on;
                            audio.send_command(AudioCommand::SetScannerOn(state.scanner_on));
                            modern.dirty = true;
                        }
                        for (lbl, mode) in [
                            ("V1", ScannerMode::V1),
                            ("V2", ScannerMode::V2),
                            ("V3", ScannerMode::V3),
                            ("C1", ScannerMode::C1),
                            ("C2", ScannerMode::C2),
                            ("C3", ScannerMode::C3),
                        ] {
                            if chip_button(ui, lbl, state.scanner_mode == mode, ACCENT_ORGAN)
                                .clicked()
                            {
                                state.scanner_mode = mode;
                                audio.send_command(AudioCommand::SetScannerMode(mode));
                                modern.dirty = true;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("PERC")
                                .size(8.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        let mut p_chg = false;
                        if chip_button(ui, "On", state.perc_on, ACCENT_ORGAN).clicked() {
                            state.perc_on = !state.perc_on;
                            p_chg = true;
                        }
                        if chip_button(ui, "3rd", state.perc_third, ACCENT_ORGAN).clicked() {
                            state.perc_third = !state.perc_third;
                            p_chg = true;
                        }
                        if chip_button(ui, "Fast", state.perc_fast, ACCENT_ORGAN).clicked() {
                            state.perc_fast = !state.perc_fast;
                            p_chg = true;
                        }
                        if chip_button(ui, "Soft", state.perc_soft, ACCENT_ORGAN).clicked() {
                            state.perc_soft = !state.perc_soft;
                            p_chg = true;
                        }
                        if p_chg {
                            audio.send_command(AudioCommand::SetPercussion {
                                enabled: state.perc_on,
                                soft: state.perc_soft,
                                fast: state.perc_fast,
                                third: state.perc_third,
                            });
                            modern.dirty = true;
                        }
                        if chip_button(ui, "Poly", state.organ_ui.perc_poly, ACCENT_ORGAN).clicked()
                        {
                            state.organ_ui.perc_poly = !state.organ_ui.perc_poly;
                            audio.send_command(AudioCommand::Organ(OrganEdit::PercPoly(
                                state.organ_ui.perc_poly,
                            )));
                        }
                    });
                });
            });
        });
    });
}

/// Renders Bay 2: Piano (Sky-Blue accent), with inline frosted empty state when no `.ns4b` bank is loaded.
pub fn render_piano_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &BackupLibraryState,
) {
    let bank_loaded = library.archive.is_some() || state.loaded_piano_name.is_some();
    module_card_frame(ACCENT_PIANO).show(ui, |ui| {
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
            if sound_pill_button(ui, pname, ACCENT_PIANO) {
                modern.browser_open = true;
                modern.browser_scope = BrowserScope::Piano;
            }
            if chip_button(ui, "FX", state.fx_focus == 1, ACCENT_FX).clicked() {
                state.fx_focus = 1;
            }
        });
        ui.separator();

        if !bank_loaded {
            // Clear inline empty state explaining why Piano needs .ns4b
            ui.vertical_centered(|ui| {
                ui.add_space(36.0);
                ui.label(
                    egui::RichText::new("Piano Library Not Loaded")
                        .size(13.0)
                        .strong()
                        .color(TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Load a .ns4b Sound Bank to unlock Grand, Upright & Electric Piano samples.\nOrgan & Analog Synth work right away.",
                    )
                    .size(10.0)
                    .color(TEXT_SECONDARY),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.add_space(36.0);
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Open Quick Setup")
                                    .size(10.5)
                                    .strong()
                                    .color(Color32::from_rgb(9, 11, 16)),
                            )
                            .fill(ACCENT_PIANO)
                            .corner_radius(CornerRadius::same(5)),
                        )
                        .clicked()
                    {
                        modern.setup_wizard_open = true;
                    }
                    if ui.button("Settings -> Library").clicked() {
                        modern.settings_open = true;
                        modern.settings_tab = super::state::SettingsTab::Library;
                    }
                });
                ui.add_space(40.0);
            });
            return;
        }

        ui.horizontal_top(|ui| {
            // Layer Strip
            ui.vertical(|ui| {
                ui.set_width(58.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        if chip_button(ui, "A", state.piano_a_active, ACCENT_PIANO).clicked() {
                            state.piano_a_active = !state.piano_a_active;
                            audio.send_command(AudioCommand::SetLayerActive(2, state.piano_a_active));
                        }
                        if vertical_fader(ui, &mut state.piano_a_level, ACCENT_PIANO, 88.0) {
                            audio.send_command(AudioCommand::SetPianoLevel(state.piano_a_level));
                            modern.dirty = true;
                        }
                    });
                    ui.vertical(|ui| {
                        if chip_button(ui, "B", state.piano_b_active, ACCENT_PIANO).clicked() {
                            state.piano_b_active = !state.piano_b_active;
                            audio.send_command(AudioCommand::SetLayerActive(3, state.piano_b_active));
                        }
                        if vertical_fader(ui, &mut state.piano_b_level, ACCENT_PIANO, 88.0) {
                            audio.send_command(AudioCommand::SetPianoBLevel(state.piano_b_level));
                            modern.dirty = true;
                        }
                    });
                });
                let (oct_chg, flags_chg) = zone_and_flags_strip(
                    ui,
                    ACCENT_PIANO,
                    &mut state.piano_octave,
                    &mut modern.piano_sus,
                    &mut modern.piano_pb,
                    &mut modern.piano_aux,
                    &mut modern.piano_zones,
                );
                if oct_chg {
                    audio.send_command(AudioCommand::Piano(PianoEdit::OctaveShift {
                        layer: 0,
                        octaves: state.piano_octave,
                    }));
                    modern.dirty = true;
                }
                if flags_chg {
                    audio.send_command(AudioCommand::Piano(PianoEdit::Zone {
                        layer: 0,
                        leds: modern.piano_zones,
                    }));
                    audio.send_command(AudioCommand::Piano(PianoEdit::Sustped(modern.piano_sus)));
                    audio.send_command(AudioCommand::Piano(PianoEdit::Pstick(modern.piano_pb)));
                    audio.send_command(AudioCommand::Piano(PianoEdit::AuxKb {
                        layer: 0,
                        on: modern.piano_aux,
                    }));
                    modern.dirty = true;
                }
            });

            // Piano Controls
            ui.vertical(|ui| {
                sub_panel(ui, |ui| {
                    ui.label(egui::RichText::new("CATEGORY").size(8.5).strong().color(TEXT_MUTED));
                    ui.horizontal_wrapped(|ui| {
                        for (lbl, cat) in [
                            ("Grand", PianoCategory::Grand),
                            ("Upright", PianoCategory::Upright),
                            ("Electric", PianoCategory::Electric),
                            ("Clav/Hps", PianoCategory::Clav),
                            ("Digital", PianoCategory::Digital),
                            ("Layer", PianoCategory::Misc),
                        ] {
                            if chip_button(ui, lbl, state.piano_cat == cat, ACCENT_PIANO).clicked() {
                                state.piano_cat = cat;
                                audio.send_command(AudioCommand::SetPianoCategory(cat));
                                modern.dirty = true;
                            }
                        }
                    });
                });

                sub_panel(ui, |ui| {
                    ui.label(egui::RichText::new("ACOUSTICS").size(8.5).strong().color(TEXT_MUTED));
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
                        if chip_button(ui, "Pedal Noise", state.pedal_noise, ACCENT_PIANO).clicked() {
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
                        ui.label(egui::RichText::new("KB TOUCH").size(8.5).strong().color(TEXT_MUTED));
                        for (lbl, t) in [
                            ("Light", VelocityTouch::Light),
                            ("Normal", VelocityTouch::Medium),
                            ("Heavy", VelocityTouch::Heavy),
                        ] {
                            if chip_button(ui, lbl, state.piano_touch == t, ACCENT_PIANO).clicked() {
                                state.piano_touch = t;
                                audio.send_command(AudioCommand::SetPianoTouch(t));
                                modern.dirty = true;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("DYN COMP").size(8.5).strong().color(TEXT_MUTED));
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
                        ui.label(egui::RichText::new("UNI").size(8.5).strong().color(TEXT_MUTED));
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
                    ui.label(egui::RichText::new("TIMBRE VOICING").size(8.5).strong().color(TEXT_MUTED));
                    ui.horizontal_wrapped(|ui| {
                        for (lbl, tim) in [
                            ("Neutral", PianoTimbre::Off),
                            ("Soft", PianoTimbre::Soft),
                            ("Mid", PianoTimbre::Mid),
                            ("Bright", PianoTimbre::Bright),
                            ("Dyno 1", PianoTimbre::Dyno1),
                            ("Dyno 2", PianoTimbre::Dyno2),
                        ] {
                            if chip_button(ui, lbl, state.piano_timbre == tim, ACCENT_PIANO).clicked()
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

/// Renders Bay 3: Synth (Violet accent) with live Osc/Filter scope and 3 Serum-style sub-tabs.
pub fn render_synth_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let morph = modern.morph_assign_source.is_some();
    module_card_frame(ACCENT_SYNTH).show(ui, |ui| {
        let mut section_on = state.synth_a_active || state.synth_b_active || state.synth_c_active;
        ui.horizontal(|ui| {
            if power_button(ui, &mut section_on, ACCENT_SYNTH).clicked() {
                state.synth_a_active = section_on;
                if !section_on {
                    state.synth_b_active = false;
                    state.synth_c_active = false;
                }
                audio.send_command(AudioCommand::SetLayerActive(4, state.synth_a_active));
                audio.send_command(AudioCommand::SetLayerActive(5, state.synth_b_active));
                audio.send_command(AudioCommand::SetLayerActive(6, state.synth_c_active));
            }
            ui.label(
                egui::RichText::new("SYNTH")
                    .size(10.5)
                    .strong()
                    .color(ACCENT_SYNTH),
            );
            let sname = state
                .loaded_sample_name
                .as_deref()
                .unwrap_or("Analog Warm Saw");
            if sound_pill_button(ui, sname, ACCENT_SYNTH) {
                modern.browser_open = true;
                modern.browser_scope = BrowserScope::Synth;
            }
            if chip_button(ui, "Hold", modern.synth_kb_hold, ACCENT_SYNTH).clicked() {
                modern.synth_kb_hold = !modern.synth_kb_hold;
                audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                    SynthTarget::All,
                    SynthParam::KbHold(modern.synth_kb_hold),
                )));
            }
            if chip_button(ui, "FX", state.fx_focus == 2, ACCENT_FX).clicked() {
                state.fx_focus = 2;
            }
        });
        ui.separator();

        ui.horizontal_top(|ui| {
            // Left Layer Strip (A/B/C)
            ui.vertical(|ui| {
                ui.set_width(74.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    for (idx, (lbl, act, lvl)) in [
                        ("A", &mut state.synth_a_active, &mut state.synth_a_level),
                        ("B", &mut state.synth_b_active, &mut state.synth_b_level),
                        ("C", &mut state.synth_c_active, &mut state.synth_c_level),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        ui.vertical(|ui| {
                            if chip_button(ui, lbl, *act, ACCENT_SYNTH).clicked() {
                                *act = !*act;
                                audio.send_command(AudioCommand::SetLayerActive(4 + idx, *act));
                            }
                            if vertical_fader(ui, lvl, ACCENT_SYNTH, 88.0) {
                                let cmd = match idx {
                                    0 => AudioCommand::SetSynthLevel(*lvl),
                                    1 => AudioCommand::SetSynthBLevel(*lvl),
                                    _ => AudioCommand::SetSynthCLevel(*lvl),
                                };
                                audio.send_command(cmd);
                                modern.dirty = true;
                            }
                        });
                    }
                });
                let (oct_chg, flags_chg) = zone_and_flags_strip(
                    ui,
                    ACCENT_SYNTH,
                    &mut state.synth_octave,
                    &mut modern.synth_sus,
                    &mut modern.synth_pb,
                    &mut modern.synth_aux,
                    &mut modern.synth_zones,
                );
                if oct_chg {
                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                        SynthTarget::Layer(0),
                        SynthParam::Octave(state.synth_octave),
                    )));
                    modern.dirty = true;
                }
                if flags_chg {
                    audio.send_command(AudioCommand::Synth(SynthEdit::Zone {
                        layer: 0,
                        leds: modern.synth_zones,
                    }));
                    audio.send_command(AudioCommand::Synth(SynthEdit::Sustped(modern.synth_sus)));
                    audio.send_command(AudioCommand::Synth(SynthEdit::Pstick(modern.synth_pb)));
                    audio.send_command(AudioCommand::Synth(SynthEdit::AuxKb {
                        layer: 0,
                        on: modern.synth_aux,
                    }));
                    modern.dirty = true;
                }
            });

            // Synth Main Content
            ui.vertical(|ui| {
                let title = format!("{:?} · {:?}", state.synth_osc_mode, state.synth_waveform);
                synth_scope(
                    ui,
                    state.synth_cutoff,
                    state.synth_resonance,
                    state.synth_detune,
                    &title,
                );

                // Sub-Tab Switcher
                ui.horizontal(|ui| {
                    for (lbl, tab) in [
                        ("Osc & Filter", SynthSubTab::OscFilter),
                        ("Env & LFO", SynthSubTab::EnvLfo),
                        ("Arp / Gate", SynthSubTab::ArpGate),
                    ] {
                        if chip_button(ui, lbl, modern.synth_sub_tab == tab, ACCENT_SYNTH).clicked()
                        {
                            modern.synth_sub_tab = tab;
                        }
                    }
                });

                match modern.synth_sub_tab {
                    SynthSubTab::OscFilter => {
                        sub_panel(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (lbl, m) in [
                                    ("Analog", SynthOscMode::Analog),
                                    ("Wavetbl", SynthOscMode::Wavetable),
                                    ("FM", SynthOscMode::Fm),
                                    ("Sample", SynthOscMode::Sample),
                                ] {
                                    if chip_button(ui, lbl, state.synth_osc_mode == m, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        state.synth_osc_mode = m;
                                        audio.send_command(AudioCommand::SetSynthOscMode(m));
                                        modern.dirty = true;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if arc_knob(
                                    ui,
                                    "Detune",
                                    &mut state.synth_detune,
                                    0.0,
                                    1.0,
                                    0.2,
                                    "%",
                                    ACCENT_SYNTH,
                                    28.0,
                                    morph,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthDetune(
                                        state.synth_detune,
                                    ));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Drive",
                                    &mut state.synth_drive,
                                    0.0,
                                    1.0,
                                    0.15,
                                    "%",
                                    ACCENT_SYNTH,
                                    28.0,
                                    false,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthDrive(
                                        state.synth_drive,
                                    ));
                                    modern.dirty = true;
                                }
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("VIB / PRIO")
                                            .size(8.0)
                                            .strong()
                                            .color(TEXT_MUTED),
                                    );
                                    let vibs = [
                                        ("Vib: Off", VibratoMode::Off),
                                        ("Vib: Wheel", VibratoMode::Wheel),
                                        ("Vib: AT", VibratoMode::Aftertouch),
                                        ("Vib: Delay", VibratoMode::Delay),
                                    ];
                                    egui::ComboBox::from_id_salt("modern_synth_vib")
                                        .width(82.0)
                                        .selected_text(vibs[modern.synth_vibrato_idx].0)
                                        .show_ui(ui, |ui| {
                                            for (i, (lbl, mode)) in vibs.iter().enumerate() {
                                                if ui
                                                    .selectable_value(
                                                        &mut modern.synth_vibrato_idx,
                                                        i,
                                                        *lbl,
                                                    )
                                                    .changed()
                                                {
                                                    audio.send_command(AudioCommand::Synth(
                                                        SynthEdit::Param(
                                                            SynthTarget::Layer(0),
                                                            SynthParam::VibratoMode(*mode),
                                                        ),
                                                    ));
                                                }
                                            }
                                        });
                                    let prios = [
                                        ("Prio: Last", NotePriority::Off),
                                        ("Prio: Low", NotePriority::Lo),
                                        ("Prio: High", NotePriority::Hi),
                                    ];
                                    egui::ComboBox::from_id_salt("modern_synth_prio")
                                        .width(82.0)
                                        .selected_text(prios[modern.synth_priority_idx].0)
                                        .show_ui(ui, |ui| {
                                            for (i, (lbl, pr)) in prios.iter().enumerate() {
                                                if ui
                                                    .selectable_value(
                                                        &mut modern.synth_priority_idx,
                                                        i,
                                                        *lbl,
                                                    )
                                                    .changed()
                                                {
                                                    audio.send_command(AudioCommand::Synth(
                                                        SynthEdit::Param(
                                                            SynthTarget::Layer(0),
                                                            SynthParam::Priority(*pr),
                                                        ),
                                                    ));
                                                }
                                            }
                                        });
                                });
                            });
                        });

                        sub_panel(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new("FILTER")
                                        .size(8.5)
                                        .strong()
                                        .color(TEXT_MUTED),
                                );
                                for (lbl, fm) in [
                                    ("LP12", FilterModel::Lp12),
                                    ("LP24", FilterModel::Lp24),
                                    ("Ladder", FilterModel::Ladder24),
                                    ("BP", FilterModel::BandPass),
                                    ("HP", FilterModel::HighPass),
                                ] {
                                    if chip_button(
                                        ui,
                                        lbl,
                                        state.synth_filter_model == fm,
                                        ACCENT_SYNTH,
                                    )
                                    .clicked()
                                    {
                                        state.synth_filter_model = fm;
                                        audio.send_command(AudioCommand::SetSynthFilterModel(fm));
                                        modern.dirty = true;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                if arc_knob(
                                    ui,
                                    "Cutoff",
                                    &mut state.synth_cutoff,
                                    0.0,
                                    1.0,
                                    0.62,
                                    "%",
                                    ACCENT_SYNTH,
                                    30.0,
                                    morph,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthCutoff(
                                        state.synth_cutoff,
                                    ));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Res",
                                    &mut state.synth_resonance,
                                    0.0,
                                    1.0,
                                    0.28,
                                    "%",
                                    ACCENT_SYNTH,
                                    30.0,
                                    morph,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthResonance(
                                        state.synth_resonance,
                                    ));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Osc Env",
                                    &mut modern.osc_env_amt,
                                    -1.0,
                                    1.0,
                                    0.18,
                                    "%",
                                    ACCENT_SYNTH,
                                    30.0,
                                    morph,
                                ) {
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::OscEnvAmount(modern.osc_env_amt),
                                    )));
                                    modern.dirty = true;
                                }
                            });
                        });
                    }
                    SynthSubTab::EnvLfo => {
                        sub_panel(ui, |ui| {
                            ui.label(
                                egui::RichText::new("AMP & MOD ENVELOPES")
                                    .size(8.5)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.horizontal(|ui| {
                                if arc_knob(
                                    ui,
                                    "Amp A",
                                    &mut state.synth_attack,
                                    0.0,
                                    1.0,
                                    0.05,
                                    "%",
                                    ACCENT_SYNTH,
                                    25.0,
                                    false,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthAttack(
                                        state.synth_attack,
                                    ));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Amp D",
                                    &mut state.synth_decay,
                                    0.0,
                                    1.0,
                                    0.45,
                                    "%",
                                    ACCENT_SYNTH,
                                    25.0,
                                    false,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthDecay(
                                        state.synth_decay,
                                    ));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Amp R",
                                    &mut state.synth_release,
                                    0.0,
                                    1.0,
                                    0.35,
                                    "%",
                                    ACCENT_SYNTH,
                                    25.0,
                                    false,
                                ) {
                                    audio.send_command(AudioCommand::SetSynthRelease(
                                        state.synth_release,
                                    ));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Mod A",
                                    &mut modern.mod_atk,
                                    0.0,
                                    1.0,
                                    0.08,
                                    "%",
                                    ACCENT_SYNTH,
                                    25.0,
                                    false,
                                ) {
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::OscEnvAttack(modern.mod_atk),
                                    )));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Mod D",
                                    &mut modern.mod_dec,
                                    0.0,
                                    1.0,
                                    0.50,
                                    "%",
                                    ACCENT_SYNTH,
                                    25.0,
                                    false,
                                ) {
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::OscEnvDecay(modern.mod_dec),
                                    )));
                                    modern.dirty = true;
                                }
                            });
                        });
                        sub_panel(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new("LFO")
                                        .size(8.5)
                                        .strong()
                                        .color(TEXT_MUTED),
                                );
                                let shapes = [
                                    ("Tri", LfoShape::Triangle),
                                    ("Saw", LfoShape::Saw),
                                    ("Sqr", LfoShape::Square),
                                    ("S&H", LfoShape::SampleAndHold),
                                ];
                                for (i, (lbl, shp)) in shapes.iter().enumerate() {
                                    if chip_button(ui, lbl, modern.lfo_shape_idx == i, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        modern.lfo_shape_idx = i;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(0),
                                            SynthParam::LfoShape(*shp),
                                        )));
                                    }
                                }
                                let dests = [
                                    ("Flt", LfoDestination::FilterCutoff),
                                    ("Osc", LfoDestination::OscPitch),
                                    ("Ctrl", LfoDestination::OscCtrl),
                                ];
                                for (i, (lbl, dst)) in dests.iter().enumerate() {
                                    if chip_button(ui, lbl, modern.lfo_dest_idx == i, ACCENT_SYNTH)
                                        .clicked()
                                    {
                                        modern.lfo_dest_idx = i;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(0),
                                            SynthParam::LfoDest(*dst),
                                        )));
                                    }
                                }
                                if chip_button(ui, "Sync", modern.lfo_sync, ACCENT_SYNTH).clicked()
                                {
                                    modern.lfo_sync = !modern.lfo_sync;
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::LfoClockSync(modern.lfo_sync),
                                    )));
                                }
                            });
                            ui.horizontal(|ui| {
                                if arc_knob(
                                    ui,
                                    "Rate",
                                    &mut modern.lfo_rate,
                                    0.0,
                                    1.0,
                                    0.42,
                                    "%",
                                    ACCENT_SYNTH,
                                    24.0,
                                    morph,
                                ) {
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::LfoRate(0.1 + modern.lfo_rate * 19.9),
                                    )));
                                    modern.dirty = true;
                                }
                                if arc_knob(
                                    ui,
                                    "Amt",
                                    &mut modern.lfo_amt,
                                    0.0,
                                    1.0,
                                    0.22,
                                    "%",
                                    ACCENT_SYNTH,
                                    24.0,
                                    morph,
                                ) {
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::LfoAmount(modern.lfo_amt),
                                    )));
                                    modern.dirty = true;
                                }
                                if chip_button(ui, "Env->Pitch", modern.mod_to_pitch, ACCENT_SYNTH)
                                    .clicked()
                                {
                                    modern.mod_to_pitch = !modern.mod_to_pitch;
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::OscEnvToPitch(modern.mod_to_pitch),
                                    )));
                                }
                            });
                        });
                    }
                    SynthSubTab::ArpGate => {
                        sub_panel(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if chip_button(ui, "Run", modern.arp_run, ACCENT_SYNTH).clicked() {
                                    modern.arp_run = !modern.arp_run;
                                    let mode = if modern.arp_run {
                                        ArpMode::Up
                                    } else {
                                        ArpMode::Off
                                    };
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::ArpMode(mode),
                                    )));
                                }
                                if chip_button(ui, "KB Sync", modern.arp_kb_sync, ACCENT_SYNTH)
                                    .clicked()
                                {
                                    modern.arp_kb_sync = !modern.arp_kb_sync;
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::KbSync(modern.arp_kb_sync),
                                    )));
                                }
                                if chip_button(ui, "Mst Clk", modern.arp_mst_clk, ACCENT_SYNTH)
                                    .clicked()
                                {
                                    modern.arp_mst_clk = !modern.arp_mst_clk;
                                    audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                        SynthTarget::Layer(0),
                                        SynthParam::ArpClockSync(modern.arp_mst_clk),
                                    )));
                                }
                                for oct in 1..=4u8 {
                                    if chip_button(
                                        ui,
                                        &format!("{oct} Oct"),
                                        modern.arp_range_oct == oct,
                                        ACCENT_SYNTH,
                                    )
                                    .clicked()
                                    {
                                        modern.arp_range_oct = oct;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(0),
                                            SynthParam::ArpRange(oct),
                                        )));
                                    }
                                }
                            });
                            ui.label(
                                egui::RichText::new("16-STEP PATTERN / GATE")
                                    .size(8.5)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for step in &mut modern.arp_steps {
                                    let fill = if *step {
                                        dim_accent(ACCENT_SYNTH, 120)
                                    } else {
                                        BG_INSET
                                    };
                                    let stroke = if *step { ACCENT_SYNTH } else { BORDER_SUBTLE };
                                    if ui
                                        .add_sized(
                                            [14.0, 22.0],
                                            egui::Button::new("")
                                                .fill(fill)
                                                .stroke(Stroke::new(1.0_f32, stroke))
                                                .corner_radius(CornerRadius::same(3)),
                                        )
                                        .clicked()
                                    {
                                        *step = !*step;
                                        audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                            SynthTarget::Layer(0),
                                            SynthParam::PatternOn(true),
                                        )));
                                    }
                                }
                            });
                        });
                    }
                }
            });
        });
    });
}

/// Renders Bay 4: Effects (Emerald accent) with 2x3 modular cards including Comp GR meter & Reverb 3x2 grid.
pub fn render_effects_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let morph = modern.morph_assign_source.is_some();
    module_card_frame(ACCENT_FX).show(ui, |ui| {
        ui.horizontal(|ui| {
            let mut fx_on = true;
            let _ = power_button(ui, &mut fx_on, ACCENT_FX);
            ui.label(
                egui::RichText::new("EFFECTS")
                    .size(10.5)
                    .strong()
                    .color(ACCENT_FX),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                for (idx, lbl) in [(3, "Glb"), (2, "Syn"), (1, "Pno"), (0, "Org")] {
                    if chip_button(ui, lbl, state.fx_focus == idx, ACCENT_FX).clicked() {
                        state.fx_focus = idx;
                    }
                }
            });
        });
        ui.separator();

        egui::Grid::new("modern_fx_2x3")
            .num_columns(2)
            .spacing(Vec2::new(6.0, 6.0))
            .show(ui, |ui| {
                // Row 1: Mod 1 & Mod 2
                sub_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("MOD 1")
                                .size(9.0)
                                .strong()
                                .color(ACCENT_FX),
                        );
                        egui::ComboBox::from_id_salt("modern_mod1")
                            .width(78.0)
                            .selected_text(format!("{:?}", state.mod1_type))
                            .show_ui(ui, |ui| {
                                for m in [
                                    Mod1Type::Tremolo,
                                    Mod1Type::AutoPan,
                                    Mod1Type::RingMod,
                                    Mod1Type::Wah,
                                    Mod1Type::AutoWah,
                                    Mod1Type::Pump,
                                ] {
                                    if ui
                                        .selectable_value(&mut state.mod1_type, m, format!("{m:?}"))
                                        .changed()
                                    {
                                        audio.send_command(AudioCommand::SetFxMod1 {
                                            kind: state.mod1_type,
                                            rate: state.mod1_rate,
                                            amount: state.mod1_amount,
                                        });
                                    }
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        let r = arc_knob(
                            ui,
                            "Rate",
                            &mut state.mod1_rate,
                            0.0,
                            1.0,
                            0.4,
                            "%",
                            ACCENT_FX,
                            24.0,
                            morph,
                        );
                        let a = arc_knob(
                            ui,
                            "Amt",
                            &mut state.mod1_amount,
                            0.0,
                            1.0,
                            0.0,
                            "%",
                            ACCENT_FX,
                            24.0,
                            morph,
                        );
                        if r || a {
                            audio.send_command(AudioCommand::SetFxMod1 {
                                kind: state.mod1_type,
                                rate: state.mod1_rate,
                                amount: state.mod1_amount,
                            });
                            modern.dirty = true;
                        }
                    });
                });

                sub_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("MOD 2")
                                .size(9.0)
                                .strong()
                                .color(ACCENT_FX),
                        );
                        egui::ComboBox::from_id_salt("modern_mod2")
                            .width(78.0)
                            .selected_text(format!("{:?}", state.mod2_type))
                            .show_ui(ui, |ui| {
                                for m in [
                                    Mod2Type::Chorus,
                                    Mod2Type::Flanger,
                                    Mod2Type::Phaser,
                                    Mod2Type::Vibe,
                                    Mod2Type::Ensemble,
                                    Mod2Type::Spin,
                                ] {
                                    if ui
                                        .selectable_value(&mut state.mod2_type, m, format!("{m:?}"))
                                        .changed()
                                    {
                                        audio.send_command(AudioCommand::SetFxMod2 {
                                            kind: state.mod2_type,
                                            rate: state.mod2_rate,
                                            amount: state.mod2_amount,
                                        });
                                    }
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        let r = arc_knob(
                            ui,
                            "Rate",
                            &mut state.mod2_rate,
                            0.0,
                            1.0,
                            0.3,
                            "%",
                            ACCENT_FX,
                            24.0,
                            false,
                        );
                        let a = arc_knob(
                            ui,
                            "Amt",
                            &mut state.mod2_amount,
                            0.0,
                            1.0,
                            0.35,
                            "%",
                            ACCENT_FX,
                            24.0,
                            morph,
                        );
                        if r || a {
                            audio.send_command(AudioCommand::SetFxMod2 {
                                kind: state.mod2_type,
                                rate: state.mod2_rate,
                                amount: state.mod2_amount,
                            });
                            modern.dirty = true;
                        }
                    });
                });
                ui.end_row();

                // Row 2: Delay & Amp/EQ
                let fx_slot = (state.fx_focus as u8).min(5);
                sub_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        if chip_button(ui, "DELAY", state.delay_on, ACCENT_FX).clicked() {
                            state.delay_on = !state.delay_on;
                            audio.send_command(AudioCommand::SetFxDelay {
                                enabled: state.delay_on,
                                feedback: state.delay_feedback,
                                mix: state.delay_mix,
                            });
                        }
                        if chip_button(ui, "PP", modern.fx_dly_pp, ACCENT_FX).clicked() {
                            modern.fx_dly_pp = !modern.fx_dly_pp;
                            audio.send_command(AudioCommand::Fx(FxEdit::Flag {
                                slot: fx_slot,
                                param: FxFlag::DelayPingPong,
                                on: modern.fx_dly_pp,
                            }));
                        }
                        if chip_button(ui, "Ana", modern.fx_dly_ana, ACCENT_FX).clicked() {
                            modern.fx_dly_ana = !modern.fx_dly_ana;
                            audio.send_command(AudioCommand::Fx(FxEdit::Flag {
                                slot: fx_slot,
                                param: FxFlag::DelayAnalog,
                                on: modern.fx_dly_ana,
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        let f = arc_knob(
                            ui,
                            "Fdbk",
                            &mut state.delay_feedback,
                            0.0,
                            1.0,
                            0.35,
                            "%",
                            ACCENT_FX,
                            24.0,
                            false,
                        );
                        let m = arc_knob(
                            ui,
                            "Mix",
                            &mut state.delay_mix,
                            0.0,
                            1.0,
                            0.25,
                            "%",
                            ACCENT_FX,
                            24.0,
                            morph,
                        );
                        if f || m {
                            audio.send_command(AudioCommand::SetFxDelay {
                                enabled: state.delay_on,
                                feedback: state.delay_feedback,
                                mix: state.delay_mix,
                            });
                            modern.dirty = true;
                        }
                    });
                });

                sub_panel(ui, |ui| {
                    ui.label(
                        egui::RichText::new("AMP / EQ")
                            .size(9.0)
                            .strong()
                            .color(ACCENT_FX),
                    );
                    ui.horizontal(|ui| {
                        let l = arc_knob(
                            ui,
                            "Low",
                            &mut state.eq_bass,
                            -12.0,
                            12.0,
                            0.0,
                            "dB",
                            ACCENT_FX,
                            22.0,
                            false,
                        );
                        let m = arc_knob(
                            ui,
                            "Mid",
                            &mut state.eq_mid,
                            -12.0,
                            12.0,
                            0.0,
                            "dB",
                            ACCENT_FX,
                            22.0,
                            false,
                        );
                        let h = arc_knob(
                            ui,
                            "High",
                            &mut state.eq_treble,
                            -12.0,
                            12.0,
                            0.0,
                            "dB",
                            ACCENT_FX,
                            22.0,
                            false,
                        );
                        let d = arc_knob(
                            ui,
                            "Drv",
                            &mut state.eq_drive,
                            0.0,
                            1.0,
                            0.0,
                            "%",
                            ACCENT_FX,
                            22.0,
                            morph,
                        );
                        if l || m || h || d {
                            audio.send_command(AudioCommand::SetFxEq {
                                drive: state.eq_drive,
                                bass: state.eq_bass,
                                mid: state.eq_mid,
                                mid_freq: state.eq_mid_freq,
                                treble: state.eq_treble,
                            });
                            modern.dirty = true;
                        }
                    });
                });
                ui.end_row();

                // Row 3: Comp (with GR Meter) & Reverb (with 3x2 Room Grid)
                sub_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("COMP")
                                .size(9.0)
                                .strong()
                                .color(ACCENT_FX),
                        );
                        if chip_button(ui, "Fast", modern.fx_comp_fast, ACCENT_FX).clicked() {
                            modern.fx_comp_fast = !modern.fx_comp_fast;
                            audio.send_command(AudioCommand::Fx(FxEdit::Flag {
                                slot: fx_slot,
                                param: FxFlag::CompFast,
                                on: modern.fx_comp_fast,
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        if arc_knob(
                            ui,
                            "Amt",
                            &mut state.master_comp,
                            0.0,
                            1.0,
                            0.25,
                            "%",
                            ACCENT_FX,
                            26.0,
                            false,
                        ) {
                            audio.send_command(AudioCommand::SetMasterComp(state.master_comp));
                            audio.send_command(AudioCommand::Fx(FxEdit::Float {
                                slot: fx_slot,
                                param: FxFloat::CompAmount,
                                value: state.master_comp,
                            }));
                            modern.dirty = true;
                        }
                        gain_reduction_meter(ui, state.master_comp);
                    });
                });

                sub_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("REVERB")
                                .size(9.0)
                                .strong()
                                .color(ACCENT_FX),
                        );
                        if chip_button(ui, "Chor", modern.fx_rev_var, ACCENT_FX).clicked() {
                            modern.fx_rev_var = !modern.fx_rev_var;
                            audio.send_command(AudioCommand::Fx(FxEdit::Flag {
                                slot: fx_slot,
                                param: FxFlag::ReverbVariation,
                                on: modern.fx_rev_var,
                            }));
                        }
                        if chip_button(ui, "Bright", modern.fx_rev_bright, ACCENT_FX).clicked() {
                            modern.fx_rev_bright = !modern.fx_rev_bright;
                            let color = if modern.fx_rev_bright {
                                ReverbColor::Bright
                            } else {
                                ReverbColor::Normal
                            };
                            audio.send_command(AudioCommand::Fx(FxEdit::ReverbColor {
                                slot: fx_slot,
                                color,
                            }));
                        }
                    });
                    ui.horizontal(|ui| {
                        if arc_knob(
                            ui,
                            "Mix",
                            &mut state.reverb_mix,
                            0.0,
                            1.0,
                            0.35,
                            "%",
                            ACCENT_FX,
                            26.0,
                            morph,
                        ) {
                            audio.send_command(AudioCommand::SetFxReverb {
                                model: state.reverb_model,
                                mix: state.reverb_mix,
                            });
                            modern.dirty = true;
                        }
                        egui::Grid::new("modern_rev_rooms")
                            .num_columns(3)
                            .spacing(Vec2::new(3.0, 3.0))
                            .show(ui, |ui| {
                                for (i, (lbl, m)) in [
                                    ("Spring", ReverbModel::Spring),
                                    ("Booth", ReverbModel::Booth),
                                    ("Room", ReverbModel::Room),
                                    ("Stage", ReverbModel::Stage),
                                    ("Hall", ReverbModel::Hall),
                                    ("Cath", ReverbModel::Cathedral),
                                ]
                                .into_iter()
                                .enumerate()
                                {
                                    if chip_button(ui, lbl, state.reverb_model == m, ACCENT_FX)
                                        .clicked()
                                    {
                                        state.reverb_model = m;
                                        audio.send_command(AudioCommand::SetFxReverb {
                                            model: state.reverb_model,
                                            mix: state.reverb_mix,
                                        });
                                        modern.dirty = true;
                                    }
                                    if i % 3 == 2 {
                                        ui.end_row();
                                    }
                                }
                            });
                    });
                });
                ui.end_row();
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_four_bays_render_without_panicking() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let library = BackupLibraryState::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_organ_bay(ui, &mut state, &mut modern, &audio);
                render_piano_bay(ui, &mut state, &mut modern, &audio, &library);
                render_synth_bay(ui, &mut state, &mut modern, &audio);
                render_effects_bay(ui, &mut state, &mut modern, &audio);
            });
        });
    }
}
