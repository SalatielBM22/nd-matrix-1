//! Organ engine bay (Amber): 9 harmonic drawbars, model selector, percussion, vibrato, rotary.

use super::{bay_card, header, layer_controls, sub_panel, zone_and_flags_strip};
use crate::audio::{AudioCommand, AudioHandle, OrganEdit};
use crate::modern_ui::layer_views::OrganView;
use crate::modern_ui::state::{BrowserScope, ModernUiState};
use crate::modern_ui::theme::{ACCENT_FX, ACCENT_ORGAN, TEXT_MUTED};
use crate::modern_ui::widgets::{
    arc_knob, chip_button, drawbar_slider, power_button, vertical_fader,
};
use crate::modern_ui::zones::Section;
use crate::panel::Stage4PanelState;
use egui::Ui;
use nord_core::organ::{OrganModel, RotarySpeed, ScannerMode};

/// Scanner edit for the panel state: the chosen mode while the scanner is on (C3 when none was
/// chosen yet, like the standalone's `SetScannerOn(true)`), `Off` otherwise.
///
/// One `OrganEdit` instead of `SetScannerOn` + `SetScannerMode`, so the plugin can map it to the
/// host's `organx_scanner_1` (the legacy pair has no stateless host mapping).
fn scanner_command(layer: usize, view: &OrganView) -> AudioCommand {
    AudioCommand::Organ(OrganEdit::Scanner {
        layer: layer as u8,
        mode: view.scanner_edit_mode(),
    })
}

/// MODEL pick of the focused layer only (the other layer keeps its model).
fn model_command(layer: usize, view: &OrganView) -> AudioCommand {
    AudioCommand::Organ(OrganEdit::LayerModel {
        layer: layer as u8,
        model: view.model,
        b3_bass: view.b3_bass,
    })
}

/// Drawbar edit: the physical positions (`LiveDrawbars`, shared by both layers) while Drawbar Live
/// is on, the focused layer's stored preset (`Drawbars`) otherwise.
fn drawbar_command(layer: usize, view: &OrganView, live: bool, live_bars: [u8; 9]) -> AudioCommand {
    AudioCommand::Organ(if live {
        OrganEdit::LiveDrawbars(live_bars)
    } else {
        OrganEdit::Drawbars {
            layer: layer as u8,
            bars: view.drawbars,
        }
    })
}

const DRAWBAR_META: [(&str, bool); 9] = [
    ("16'", false),
    ("5⅓'", false),
    ("8'", true),
    ("4'", true),
    ("2⅔'", false),
    ("2'", true),
    ("1⅗'", false),
    ("1⅓'", false),
    ("1'", true),
];

pub fn render_organ_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let morph = modern.morph_assign_source.is_some();
    let of = modern.kb.focus(Section::Organ);
    let mut ovs = [OrganView::from_state(state), modern.organ_view_b];
    bay_card(ui, ACCENT_ORGAN, |ui| {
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
            let preset_lbl = format!("{:?} Classic", ovs[of].model);
            if header::sound_header(ui, "organ", &preset_lbl, ACCENT_ORGAN, |ui| {
                if chip_button(ui, "FX", state.fx_focus == 0, ACCENT_FX).clicked() {
                    crate::modern_ui::fx_modes::leave_modes_and_send(state, audio);
                    state.fx_focus = 0;
                }
                if super::init_chip(ui, audio, Section::Organ, of, ACCENT_ORGAN) {
                    ovs = [OrganView::default(); 2];
                }
                let organ_solo = (state.organ_a_active || state.organ_b_active)
                    && !state.piano_a_active
                    && !state.piano_b_active
                    && !state.synth_a_active
                    && !state.synth_b_active
                    && !state.synth_c_active;
                if chip_button(ui, "S", organ_solo, ACCENT_ORGAN)
                    .on_hover_text("Solo Organ section")
                    .clicked()
                {
                    super::apply_solo(state, audio, Section::Organ);
                }
            }) {
                modern.browser_open = true;
                modern.browser_scope = BrowserScope::Organ;
            }
        });
        ui.separator();

        ui.scope(|ui| {
            if !(state.organ_a_active || state.organ_b_active) {
                ui.multiply_opacity(0.42);
            }
            ui.horizontal_top(|ui| {
                // Left Layer Strip
                ui.vertical(|ui| {
                    ui.set_width(68.0);
                    ui.horizontal(|ui| {
                        ui.add_space(7.0);
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.vertical(|ui| {
                            let foc = modern.kb.focus(Section::Organ) == 0;
                            let (select, toggled) = layer_controls(
                                ui,
                                "A",
                                &mut state.organ_a_active,
                                foc,
                                ACCENT_ORGAN,
                            );
                            if select {
                                modern.kb.select_layer(Section::Organ, 0);
                            }
                            if toggled {
                                audio.send_command(AudioCommand::SetLayerActive(
                                    0,
                                    state.organ_a_active,
                                ));
                            }
                            if vertical_fader(ui, &mut state.organ_a_level, ACCENT_ORGAN, 142.0) {
                                audio
                                    .send_command(AudioCommand::SetOrganLevel(state.organ_a_level));
                                modern.dirty = true;
                            }
                        });
                        ui.vertical(|ui| {
                            let foc = modern.kb.focus(Section::Organ) == 1;
                            let (select, toggled) = layer_controls(
                                ui,
                                "B",
                                &mut state.organ_b_active,
                                foc,
                                ACCENT_ORGAN,
                            );
                            if select {
                                modern.kb.select_layer(Section::Organ, 1);
                            }
                            if toggled {
                                audio.send_command(AudioCommand::SetLayerActive(
                                    1,
                                    state.organ_b_active,
                                ));
                            }
                            if vertical_fader(ui, &mut state.organ_b_level, ACCENT_ORGAN, 142.0) {
                                audio.send_command(AudioCommand::SetOrganBLevel(
                                    state.organ_b_level,
                                ));
                                modern.dirty = true;
                            }
                        });
                    });
                    let focus = modern.kb.focus(Section::Organ) as u8;
                    let mut zones = modern.kb.zones(Section::Organ);
                    let mut aux = modern.kb.aux(Section::Organ);
                    let (oct_chg, flags_chg) = zone_and_flags_strip(
                        ui,
                        ACCENT_ORGAN,
                        &mut ovs[of].octave,
                        &mut modern.organ_sus,
                        &mut modern.organ_pb,
                        &mut aux,
                        &mut zones,
                        state.split_active,
                    );
                    if oct_chg {
                        audio.send_command(AudioCommand::Organ(OrganEdit::Octave {
                            layer: of as u8,
                            shift: ovs[of].octave,
                        }));
                        modern.dirty = true;
                    }
                    if flags_chg {
                        modern.kb.set_zones(Section::Organ, zones);
                        modern.kb.set_aux(Section::Organ, aux);
                        audio.send_command(AudioCommand::Organ(OrganEdit::Zone {
                            layer: focus,
                            leds: zones,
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
                            layer: focus,
                            on: aux,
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
                                let act = ovs[of].model == m && ovs[of].b3_bass == bass;
                                if chip_button(ui, name, act, ACCENT_ORGAN).clicked() {
                                    ovs[of].model = m;
                                    ovs[of].b3_bass = bass;
                                    audio.send_command(model_command(of, &ovs[of]));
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
                                let act = state.rotary_stop == stop
                                    && (stop || state.rotary_speed == spd);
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
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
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
                                        audio.send_command(AudioCommand::SetRotaryDrive(
                                            state.rotary_drive,
                                        ));
                                        modern.dirty = true;
                                    }
                                },
                            );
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
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if chip_button(ui, "Sync", false, ACCENT_ORGAN).clicked() {
                                        audio.send_command(AudioCommand::Organ(
                                            OrganEdit::SyncPreset,
                                        ));
                                    }
                                    if chip_button(
                                        ui,
                                        "Live",
                                        state.organ_ui.drawbar_live,
                                        ACCENT_ORGAN,
                                    )
                                    .clicked()
                                    {
                                        state.organ_ui.drawbar_live = true;
                                        audio.send_command(AudioCommand::Organ(
                                            OrganEdit::DrawbarLive(true),
                                        ));
                                    }
                                    if chip_button(
                                        ui,
                                        "Preset",
                                        !state.organ_ui.drawbar_live,
                                        ACCENT_ORGAN,
                                    )
                                    .clicked()
                                    {
                                        state.organ_ui.drawbar_live = false;
                                        audio.send_command(AudioCommand::Organ(
                                            OrganEdit::DrawbarLive(false),
                                        ));
                                    }
                                },
                            );
                        });
                        ui.horizontal(|ui| {
                            let gap = ((ui.available_width() - 9.0 * 30.0) / 8.0).clamp(3.0, 26.0);
                            ui.spacing_mut().item_spacing.x = gap;
                            let live = state.organ_ui.drawbar_live;
                            let mut changed = false;
                            for (i, (foot, is_w)) in DRAWBAR_META.iter().enumerate() {
                                let bar = if live {
                                    &mut state.organ_ui.live_bars[i]
                                } else {
                                    &mut ovs[of].drawbars[i]
                                };
                                if drawbar_slider(ui, bar, foot, *is_w, 58.0) {
                                    changed = true;
                                }
                            }
                            if changed {
                                audio.send_command(drawbar_command(
                                    of,
                                    &ovs[of],
                                    live,
                                    state.organ_ui.live_bars,
                                ));
                                modern.dirty = true;
                            }
                        });
                    });

                    // Vib/Chorus & Percussion matching HTML: [A B V1 V2 V3 C1 C2 C3] and [On 3rd Fast Soft Poly]
                    sub_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("VIB/CHOR")
                                    .size(9.0)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    for (lbl, mode) in [
                                        ("C3", ScannerMode::C3),
                                        ("C2", ScannerMode::C2),
                                        ("C1", ScannerMode::C1),
                                        ("V3", ScannerMode::V3),
                                        ("V2", ScannerMode::V2),
                                        ("V1", ScannerMode::V1),
                                    ] {
                                        if chip_button(
                                            ui,
                                            lbl,
                                            ovs[of].scanner_on && ovs[of].scanner_mode == mode,
                                            ACCENT_ORGAN,
                                        )
                                        .clicked()
                                        {
                                            ovs[of].scanner_mode = mode;
                                            ovs[of].scanner_on = true;
                                            audio.send_command(scanner_command(of, &ovs[of]));
                                            modern.dirty = true;
                                        }
                                    }
                                    if chip_button(ui, "B", ovs[1].scanner_on, ACCENT_ORGAN)
                                        .clicked()
                                    {
                                        ovs[1].scanner_on = !ovs[1].scanner_on;
                                        audio.send_command(scanner_command(1, &ovs[1]));
                                        modern.dirty = true;
                                    }
                                    if chip_button(ui, "A", ovs[0].scanner_on, ACCENT_ORGAN)
                                        .clicked()
                                    {
                                        ovs[0].scanner_on = !ovs[0].scanner_on;
                                        audio.send_command(scanner_command(0, &ovs[0]));
                                        modern.dirty = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(3.0);
                        ui.horizontal(|ui| {
                            let mut p_chg = false;
                            ui.label(
                                egui::RichText::new("PERCUSSION")
                                    .size(9.0)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if chip_button(
                                        ui,
                                        "Poly",
                                        state.organ_ui.perc_poly,
                                        ACCENT_ORGAN,
                                    )
                                    .clicked()
                                    {
                                        state.organ_ui.perc_poly = !state.organ_ui.perc_poly;
                                        audio.send_command(AudioCommand::Organ(
                                            OrganEdit::PercPoly(state.organ_ui.perc_poly),
                                        ));
                                    }
                                    if chip_button(ui, "Soft", ovs[of].perc_soft, ACCENT_ORGAN)
                                        .clicked()
                                    {
                                        ovs[of].perc_soft = !ovs[of].perc_soft;
                                        p_chg = true;
                                    }
                                    if chip_button(ui, "Fast", ovs[of].perc_fast, ACCENT_ORGAN)
                                        .clicked()
                                    {
                                        ovs[of].perc_fast = !ovs[of].perc_fast;
                                        p_chg = true;
                                    }
                                    if chip_button(ui, "3rd", ovs[of].perc_third, ACCENT_ORGAN)
                                        .clicked()
                                    {
                                        ovs[of].perc_third = !ovs[of].perc_third;
                                        p_chg = true;
                                    }
                                    if chip_button(ui, "On", ovs[of].perc_on, ACCENT_ORGAN)
                                        .clicked()
                                    {
                                        ovs[of].perc_on = !ovs[of].perc_on;
                                        p_chg = true;
                                    }
                                },
                            );
                            if p_chg {
                                audio.send_command(AudioCommand::Organ(OrganEdit::Percussion {
                                    layer: of as u8,
                                    on: ovs[of].perc_on,
                                    soft: ovs[of].perc_soft,
                                    fast: ovs[of].perc_fast,
                                    third: ovs[of].perc_third,
                                }));
                                modern.dirty = true;
                            }
                        });
                    });
                });
            });
        });
    });
    ovs[0].store(state);
    modern.organ_view_b = ovs[1];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn organ_bay_renders_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_organ_bay(ui, &mut state, &mut modern, &audio);
            });
        });
    }
}

#[cfg(test)]
mod scanner_tests {
    use super::*;

    fn edit(on: bool, mode: ScannerMode) -> AudioCommand {
        scanner_command(
            1,
            &OrganView {
                scanner_on: on,
                scanner_mode: mode,
                ..OrganView::default()
            },
        )
    }

    fn mode_of(c: AudioCommand) -> ScannerMode {
        match c {
            AudioCommand::Organ(OrganEdit::Scanner { layer: 1, mode }) => mode,
            other => panic!("not a layer B scanner edit: {other:?}"),
        }
    }

    fn organ_edit(c: AudioCommand) -> OrganEdit {
        match c {
            AudioCommand::Organ(e) => e,
            other => panic!("not an organ edit: {other:?}"),
        }
    }

    #[test]
    fn model_command_targets_the_focused_layer() {
        let v = OrganView {
            model: OrganModel::Vox,
            b3_bass: false,
            ..OrganView::default()
        };
        assert_eq!(
            organ_edit(model_command(1, &v)),
            OrganEdit::LayerModel {
                layer: 1,
                model: OrganModel::Vox,
                b3_bass: false
            }
        );
    }

    #[test]
    fn drawbar_command_sends_live_positions_only_in_live_mode() {
        let v = OrganView {
            drawbars: [1; 9],
            ..OrganView::default()
        };
        let live = [7; 9];
        assert_eq!(
            organ_edit(drawbar_command(1, &v, true, live)),
            OrganEdit::LiveDrawbars(live)
        );
        assert_eq!(
            organ_edit(drawbar_command(1, &v, false, live)),
            OrganEdit::Drawbars {
                layer: 1,
                bars: [1; 9]
            }
        );
    }

    #[test]
    fn scanner_command_carries_mode_off_and_the_c3_default() {
        assert_eq!(mode_of(edit(true, ScannerMode::V2)), ScannerMode::V2);
        assert_eq!(mode_of(edit(false, ScannerMode::V2)), ScannerMode::Off);
        assert_eq!(mode_of(edit(true, ScannerMode::Off)), ScannerMode::C3);
    }
}
