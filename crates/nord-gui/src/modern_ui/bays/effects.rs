//! Effects & Master rack bay (Emerald): Mod 1/2, Amp/EQ, Delay, Comp GR meter, Reverb room grid.

use super::{bay_card, spaced_knob_row};
use crate::audio::{AudioCommand, AudioHandle, FxEdit, FxFlag, FxFloat};
use crate::modern_ui::fx_focus::modern_fx_slot;
use crate::modern_ui::state::ModernUiState;
use crate::modern_ui::theme::ACCENT_FX;
use crate::modern_ui::widgets::{
    arc_knob, chip_button, gain_reduction_meter, led_dot, modern_select, power_button,
};
use crate::panel::Stage4PanelState;
use egui::{Ui, Vec2};
use nord_core::fx::{Mod1Type, Mod2Type, ReverbColor, ReverbModel};

pub fn render_effects_bay(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let morph = modern.morph_assign_source.is_some();
    bay_card(ui, ACCENT_FX, |ui| {
        ui.horizontal(|ui| {
            if power_button(ui, &mut modern.fx_enabled, ACCENT_FX)
                .on_hover_text("Toggle Effects Rack on/off (bypass)")
                .clicked()
            {
                // Bypass = Delay off + Reverb mix 0 (the units with an on/mix control), on every
                // chain like the standalone. Remember the real values: the plugin's host read-back
                // would otherwise return the neutral ones when the rack is switched on again.
                if modern.fx_enabled {
                    if let Some((delay_on, reverb_mix)) = modern.fx_bypass_saved.take() {
                        state.delay_on = delay_on;
                        state.reverb_mix = reverb_mix;
                    }
                } else if modern.fx_bypass_saved.is_none() {
                    modern.fx_bypass_saved = Some((state.delay_on, state.reverb_mix));
                }
                audio.send_command(AudioCommand::SetFxDelay {
                    enabled: modern.fx_enabled && state.delay_on,
                    feedback: state.delay_feedback,
                    mix: state.delay_mix,
                });
                audio.send_command(AudioCommand::SetFxReverb {
                    model: state.reverb_model,
                    mix: if modern.fx_enabled {
                        state.reverb_mix
                    } else {
                        0.0
                    },
                });
            }
            ui.label(egui::RichText::new("EFFECTS").size(10.5).strong().color(
                if modern.fx_enabled {
                    ACCENT_FX
                } else {
                    crate::modern_ui::theme::TEXT_MUTED
                },
            ));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if chip_button(ui, "Grp S", state.fx_focus == 5, ACCENT_FX).clicked() {
                    state.fx_focus = 5;
                }
                if chip_button(ui, "Grp P", state.fx_focus == 4, ACCENT_FX).clicked() {
                    state.fx_focus = 4;
                }
                ui.add_space(4.0);
                // Exact 132x21 segmented [ Pno | Org | Syn | Glb ] capsule (pixel-matched to Grp P / Grp S height)
                let (cap_rect, _) =
                    ui.allocate_exact_size(Vec2::new(132.0, 21.0), egui::Sense::hover());
                ui.painter().rect(
                    cap_rect,
                    egui::CornerRadius::same(5),
                    crate::modern_ui::theme::bg_inset(),
                    egui::Stroke::new(1.0_f32, crate::modern_ui::theme::border_subtle()),
                    egui::StrokeKind::Inside,
                );
                let inner = cap_rect.shrink(2.0);
                let seg_w = inner.width() / 4.0;
                for (i, (idx, lbl)) in [(1, "Pno"), (0, "Org"), (2, "Syn"), (3, "Glb")]
                    .into_iter()
                    .enumerate()
                {
                    let seg = egui::Rect::from_min_max(
                        egui::Pos2::new(inner.left() + i as f32 * seg_w, inner.top()),
                        egui::Pos2::new(inner.left() + (i + 1) as f32 * seg_w, inner.bottom()),
                    );
                    let id = ui.make_persistent_id(("fx_focus_seg", idx));
                    let resp = ui
                        .interact(seg, id, egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let active = state.fx_focus == idx;
                    if active {
                        ui.painter().rect_filled(
                            seg,
                            egui::CornerRadius::same(4),
                            crate::modern_ui::theme::bg_surface_3(),
                        );
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            seg,
                            egui::CornerRadius::same(4),
                            crate::modern_ui::theme::bg_surface_2(),
                        );
                    }
                    let txt = if active {
                        crate::modern_ui::theme::text_primary()
                    } else {
                        crate::modern_ui::theme::TEXT_MUTED
                    };
                    ui.painter().text(
                        seg.center(),
                        egui::Align2::CENTER_CENTER,
                        lbl,
                        egui::FontId::proportional(9.5),
                        txt,
                    );
                    if resp.clicked() {
                        state.fx_focus = idx;
                    }
                }
            });
        });
        ui.separator();

        // Greyed and not editable while bypassed: an edit then would be lost when the saved
        // Delay / Reverb values come back on switch-on.
        ui.add_enabled_ui(modern.fx_enabled, |ui| {
            if !modern.fx_enabled {
                ui.multiply_opacity(0.42);
            }
            let gap = 8.0_f32;
            let card_w = ((ui.available_width() - gap) * 0.5).max(228.0);
            let inner_w = (card_w - 16.0).max(212.0);
            let fx_card = |ui: &mut Ui, min_h: f32, body: Box<dyn FnOnce(&mut Ui) + '_>| {
                let fill = if crate::modern_ui::theme::is_light_mode() {
                    egui::Color32::from_rgb(241, 245, 249)
                } else {
                    egui::Color32::from_rgba_unmultiplied(11, 14, 20, 185)
                };
                egui::Frame::NONE
                    .fill(fill)
                    .stroke(egui::Stroke::new(
                        1.0_f32,
                        crate::modern_ui::theme::border_subtle(),
                    ))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(inner_w);
                            ui.set_min_height(min_h);
                            body(ui);
                        });
                    });
            };

            // Row 1: Mod 1 & Mod 2
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                fx_card(
                    ui,
                    78.0,
                    Box::new(|ui| {
                        ui.horizontal(|ui| {
                            led_dot(ui, state.mod1_amount > 0.01, ACCENT_FX);
                            ui.label(
                                egui::RichText::new("MOD 1")
                                    .size(9.5)
                                    .strong()
                                    .color(ACCENT_FX),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    const MOD1_OPTS: [(&str, Mod1Type); 6] = [
                                        ("Tremolo", Mod1Type::Tremolo),
                                        ("AutoPan", Mod1Type::AutoPan),
                                        ("RingMod", Mod1Type::RingMod),
                                        ("Wah", Mod1Type::Wah),
                                        ("AutoWah", Mod1Type::AutoWah),
                                        ("Pump", Mod1Type::Pump),
                                    ];
                                    if modern_select(
                                        ui,
                                        "modern_mod1",
                                        &mut state.mod1_type,
                                        &MOD1_OPTS,
                                        96.0,
                                        ACCENT_FX,
                                    ) {
                                        audio.send_command(AudioCommand::SetFxMod1 {
                                            kind: state.mod1_type,
                                            rate: state.mod1_rate,
                                            amount: state.mod1_amount,
                                        });
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        spaced_knob_row(ui, 2, 50.0, |ui| {
                            let r = arc_knob(
                                ui,
                                "Rate",
                                &mut state.mod1_rate,
                                0.1,
                                10.0,
                                2.0,
                                "Hz",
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
                    }),
                );

                fx_card(
                    ui,
                    78.0,
                    Box::new(|ui| {
                        ui.horizontal(|ui| {
                            led_dot(ui, state.mod2_amount > 0.01, ACCENT_FX);
                            ui.label(
                                egui::RichText::new("MOD 2")
                                    .size(9.5)
                                    .strong()
                                    .color(ACCENT_FX),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    const MOD2_OPTS: [(&str, Mod2Type); 6] = [
                                        ("Chorus", Mod2Type::Chorus),
                                        ("Flanger", Mod2Type::Flanger),
                                        ("Phaser", Mod2Type::Phaser),
                                        ("Vibe", Mod2Type::Vibe),
                                        ("Ensemble", Mod2Type::Ensemble),
                                        ("Spin", Mod2Type::Spin),
                                    ];
                                    if modern_select(
                                        ui,
                                        "modern_mod2",
                                        &mut state.mod2_type,
                                        &MOD2_OPTS,
                                        96.0,
                                        ACCENT_FX,
                                    ) {
                                        audio.send_command(AudioCommand::SetFxMod2 {
                                            kind: state.mod2_type,
                                            rate: state.mod2_rate,
                                            amount: state.mod2_amount,
                                        });
                                    }
                                },
                            );
                        });
                        ui.add_space(4.0);
                        spaced_knob_row(ui, 2, 50.0, |ui| {
                            let r = arc_knob(
                                ui,
                                "Rate",
                                &mut state.mod2_rate,
                                0.1,
                                10.0,
                                2.0,
                                "Hz",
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
                    }),
                );
            });
            ui.add_space(6.0);
            // Row 2: Delay & Amp/EQ
            let fx_slot = modern_fx_slot(state.fx_focus, state.fx_ui.piano_b);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                fx_card(
                    ui,
                    78.0,
                    Box::new(|ui| {
                        ui.horizontal(|ui| {
                            led_dot(ui, state.delay_on, ACCENT_FX);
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
                        ui.add_space(4.0);
                        spaced_knob_row(ui, 2, 50.0, |ui| {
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
                    }),
                );

                fx_card(
                    ui,
                    78.0,
                    Box::new(|ui| {
                        ui.horizontal(|ui| {
                            ui.set_height(20.0);
                            led_dot(ui, true, ACCENT_FX);
                            ui.label(
                                egui::RichText::new("AMP / EQ")
                                    .size(9.5)
                                    .strong()
                                    .color(ACCENT_FX),
                            );
                        });
                        ui.add_space(4.0);
                        spaced_knob_row(ui, 4, 50.0, |ui| {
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
                    }),
                );
            });
            ui.add_space(6.0);
            // Row 3: Comp (with GR Meter) & Reverb (with 3x2 Room Grid)
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                fx_card(
                    ui,
                    90.0,
                    Box::new(|ui| {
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
                    }),
                );

                fx_card(
                    ui,
                    90.0,
                    Box::new(|ui| {
                        ui.horizontal(|ui| {
                            led_dot(ui, state.reverb_mix > 0.01, ACCENT_FX);
                            ui.label(
                                egui::RichText::new("REVERB")
                                    .size(9.5)
                                    .strong()
                                    .color(ACCENT_FX),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if chip_button(ui, "Bright", modern.fx_rev_bright, ACCENT_FX)
                                        .clicked()
                                    {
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
                                    if chip_button(ui, "Chor", modern.fx_rev_var, ACCENT_FX)
                                        .clicked()
                                    {
                                        modern.fx_rev_var = !modern.fx_rev_var;
                                        audio.send_command(AudioCommand::Fx(FxEdit::Flag {
                                            slot: fx_slot,
                                            param: FxFlag::ReverbVariation,
                                            on: modern.fx_rev_var,
                                        }));
                                    }
                                },
                            );
                        });
                        ui.add_space(3.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), 58.0),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| {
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
                                let cell_w = ((inner_w - 76.0) / 3.0).clamp(44.0, 96.0);
                                egui::Grid::new("modern_rev_rooms")
                                    .num_columns(3)
                                    .spacing(Vec2::new(4.0, 4.0))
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
                                            let active = state.reverb_model == m;
                                            let light = crate::modern_ui::theme::is_light_mode();
                                            let fill = if active {
                                                if light {
                                                    egui::Color32::from_rgb(209, 250, 229)
                                                } else {
                                                    crate::modern_ui::theme::dim_accent(
                                                        ACCENT_FX, 48,
                                                    )
                                                }
                                            } else {
                                                crate::modern_ui::theme::bg_surface_2()
                                            };
                                            let stroke = if active {
                                                ACCENT_FX
                                            } else {
                                                crate::modern_ui::theme::border_subtle()
                                            };
                                            let txt = if active {
                                                if light {
                                                    egui::Color32::from_rgb(6, 95, 70)
                                                } else {
                                                    crate::modern_ui::theme::TEXT_PRIMARY
                                                }
                                            } else {
                                                crate::modern_ui::theme::text_secondary()
                                            };
                                            if ui
                                                .add_sized(
                                                    [cell_w, 22.0],
                                                    egui::Button::new(
                                                        egui::RichText::new(lbl)
                                                            .size(10.0)
                                                            .strong()
                                                            .color(txt),
                                                    )
                                                    .fill(fill)
                                                    .stroke(egui::Stroke::new(1.0_f32, stroke))
                                                    .corner_radius(egui::CornerRadius::same(5)),
                                                )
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
                            },
                        );
                    }),
                );
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_bay_renders_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_effects_bay(ui, &mut state, &mut modern, &audio);
            });
        });
    }
}
