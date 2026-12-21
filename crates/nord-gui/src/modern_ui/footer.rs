//! Collapsible Performance Footer: ergonomic Pitch/Mod/AT Wheels, 2D XY Pad,
//! 4-zone Split Rail, and velocity-sensitive on-screen Keybed.

use super::state::{ExprMode, ModernUiState};
use super::theme::{
    self, dim_accent, ACCENT_MORPH, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, TEXT_MUTED,
};
use super::zones::Section;
use crate::audio::{AudioCommand, AudioHandle, SynthEdit};
use crate::panel::Stage4PanelState;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use nord_core::midi::MidiEvent;

/// Renders the collapsible performance footer (status bar + Expression module + Keybed).
pub fn render_footer(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    handle_pc_keyboard(ui.ctx(), state, modern, audio);
    // The bend range chips and readouts follow the focused Synth layer (manual p.28).
    let syn_layer = modern.kb.focus(Section::Synth);
    // Status / Collapse bar
    ui.horizontal(|ui| {
        let note_txt = match state.mouse_held_note {
            Some(n) => format!("Note MIDI {n}"),
            None => "Ready · Click keys or play MIDI".to_string(),
        };
        ui.label(
            egui::RichText::new(note_txt)
                .size(9.5)
                .monospace()
                .color(ACCENT_PIANO),
        );
        ui.label(
            egui::RichText::new("Zones: 4 (C3 / C4 / C5) · Ctrl+K Presets · Ctrl+S Save")
                .size(9.0)
                .color(TEXT_MUTED),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let lbl = if modern.keybed_collapsed {
                "SHOW KEYS"
            } else {
                "HIDE KEYS"
            };
            let (hk_rect, hk_resp) = ui.allocate_exact_size(Vec2::new(82.0, 22.0), Sense::click());
            let hk_resp = hk_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            {
                let p = ui.painter();
                let bg = if hk_resp.hovered() {
                    theme::bg_surface_3()
                } else {
                    theme::bg_surface_2()
                };
                p.rect(
                    hk_rect,
                    CornerRadius::same(5),
                    bg,
                    Stroke::new(1.0_f32, theme::border_subtle()),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    Pos2::new(hk_rect.left() + 9.0, hk_rect.center().y),
                    Align2::LEFT_CENTER,
                    lbl,
                    FontId::proportional(9.5),
                    theme::text_secondary(),
                );
                let cx = hk_rect.right() - 10.0;
                let cy = hk_rect.center().y;
                let tri = if modern.keybed_collapsed {
                    vec![
                        Pos2::new(cx - 3.0, cy + 1.5),
                        Pos2::new(cx, cy - 2.0),
                        Pos2::new(cx + 3.0, cy + 1.5),
                    ]
                } else {
                    vec![
                        Pos2::new(cx - 3.0, cy - 1.5),
                        Pos2::new(cx, cy + 2.0),
                        Pos2::new(cx + 3.0, cy - 1.5),
                    ]
                };
                p.add(egui::Shape::convex_polygon(tri, TEXT_MUTED, Stroke::NONE));
            }
            if hk_resp.clicked() {
                modern.keybed_collapsed = !modern.keybed_collapsed;
            }
        });
    });

    if modern.keybed_collapsed {
        return;
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        // Left: Ergonomic Expression Module (HTML-matched segmented [Wheels|XY Pad] & [±2|±7|±12])
        egui::Frame::NONE
            .fill(theme::bg_surface())
            .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(214.0);
                    ui.set_height(98.0);
                    ui.horizontal(|ui| {
                        // Segmented [ Wheels | XY Pad ] capsule
                        egui::Frame::NONE
                            .fill(theme::bg_inset())
                            .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::same(2))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for (lbl, mode) in
                                        [("Wheels", ExprMode::Wheels), ("XY Pad", ExprMode::XyPad)]
                                    {
                                        let active = modern.expr_mode == mode;
                                        let fill = if active {
                                            theme::bg_surface_3()
                                        } else {
                                            Color32::TRANSPARENT
                                        };
                                        let txt = if active {
                                            theme::text_primary()
                                        } else {
                                            TEXT_MUTED
                                        };
                                        if ui
                                            .add_sized(
                                                [46.0, 18.0],
                                                egui::Button::new(
                                                    egui::RichText::new(lbl)
                                                        .size(9.5)
                                                        .strong()
                                                        .color(txt),
                                                )
                                                .fill(fill)
                                                .stroke(Stroke::NONE)
                                                .corner_radius(CornerRadius::same(4)),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            modern.expr_mode = mode;
                                        }
                                    }
                                });
                            });
                        // Segmented [ ±2 | ±7 | ±12 ] capsule
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            egui::Frame::NONE
                                .fill(theme::bg_inset())
                                .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(egui::Margin::same(2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        for st in [2i8, 7, 12] {
                                            let active = state.synth_ui.pstick_range[syn_layer] == st;
                                            let fill = if active {
                                                theme::bg_surface_3()
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            let txt = if active {
                                                theme::text_primary()
                                            } else {
                                                TEXT_MUTED
                                            };
                                            if ui
                                                .add_sized(
                                                    [26.0, 18.0],
                                                    egui::Button::new(
                                                        egui::RichText::new(format!("±{st}"))
                                                            .size(9.0)
                                                            .strong()
                                                            .color(txt),
                                                    )
                                                    .fill(fill)
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(4)),
                                                )
                                                .on_hover_text("Pitch Stick range of the Synth layers (PSTICK RNG, manual p.28); Organ and Piano bend 2 semitones")
                                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                                .clicked()
                                            {
                                                set_pstick_range(state, audio, syn_layer, st);
                                            }
                                        }
                                    });
                                });
                        });
                    });
                    ui.add_space(4.0);
                    match modern.expr_mode {
                        ExprMode::Wheels => {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                render_pitch_wheel(ui, state, audio, syn_layer);
                                render_mod_wheel(ui, state, audio);
                                render_at_wheel(ui, modern, audio);
                            });
                        }
                        ExprMode::XyPad => {
                            render_xy_pad(ui, state, audio, syn_layer);
                        }
                    }
                });
            });

        // Right: 4-Zone Split Rail + Interactive Keybed (C2..C6)
        ui.vertical(|ui| {
            let w = ui.available_width().max(200.0);
            render_zone_rail(ui, state, modern, w);
            ui.add_space(3.0);
            render_keybed(ui, state, audio, w, 84.0);
        });
    });
}

/// Drives computer-keyboard playing via the shared `panel::computer_kb::drive` engine
/// (handles physical keys, ignores OS key-repeat, Spacebar sustain pedal, Z/X octave shift,
/// and releases held notes on focus loss or overlay open).
fn handle_pc_keyboard(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &ModernUiState,
    audio: &AudioHandle,
) {
    if modern.browser_open
        || modern.save_modal_open
        || modern.settings_open
        || modern.setup_wizard_open
    {
        let mut out = Vec::new();
        state.computer_kb.release_all(&mut out);
        for ev in out {
            audio.send_keyboard_midi(ev);
        }
        return;
    }
    crate::panel::computer_kb::drive(ctx, state, audio);
}

/// A bend range chip: PSTICK RNG of the focused Synth layer `layer` (manual p.28), kept in the
/// panel state so the readouts and the chip highlight follow it.
fn set_pstick_range(state: &mut Stage4PanelState, audio: &AudioHandle, layer: usize, st: i8) {
    let layer = layer.min(2);
    state.synth_ui.pstick_range[layer] = st;
    audio.send_command(AudioCommand::Synth(SynthEdit::PstickRange {
        layer: layer as u8,
        semitones: st,
    }));
}

fn send_pitch_bend(audio: &AudioHandle, norm_bipolar: f32) {
    let val = ((norm_bipolar.clamp(-1.0, 1.0) + 1.0) * 8191.5).round() as u16;
    audio.send_keyboard_midi(MidiEvent::PitchBend {
        channel: 0,
        value: val,
    });
}

fn send_mod_wheel(audio: &AudioHandle, norm: f32) {
    let val = (norm.clamp(0.0, 1.0) * 127.0).round() as u8;
    audio.send_keyboard_midi(MidiEvent::ControlChange {
        channel: 0,
        controller: nord_core::midi::cc::MOD_WHEEL,
        value: val,
    });
}

/// Draws subtle horizontal ribbed wheel lines inside Pitch / Mod / Aftertouch wells.
fn paint_wheel_ribs(p: &egui::Painter, rect: Rect) {
    let rib_col = if theme::is_light_mode() {
        Color32::from_black_alpha(20)
    } else {
        Color32::from_white_alpha(20)
    };
    let lines = 7;
    for i in 1..=lines {
        let y = rect.top() + (rect.height() * (i as f32) / ((lines + 1) as f32));
        p.line_segment(
            [
                Pos2::new(rect.left() + 6.0, y),
                Pos2::new(rect.right() - 6.0, y),
            ],
            Stroke::new(1.0_f32, rib_col),
        );
    }
}

fn render_pitch_wheel(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    audio: &AudioHandle,
    syn_layer: usize,
) {
    ui.allocate_ui_with_layout(
        Vec2::new(62.0, 72.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(56.0, 52.0), Sense::click_and_drag());
            let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let norm =
                        (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                    state.pitch_stick = (norm - 0.5) * 2.0;
                    send_pitch_bend(audio, state.pitch_stick);
                }
            } else if resp.drag_stopped() {
                state.pitch_stick = 0.0;
                send_pitch_bend(audio, 0.0);
            }
            let p = ui.painter();
            p.rect(
                rect,
                CornerRadius::same(5),
                theme::bg_inset(),
                Stroke::new(1.0_f32, theme::border_strong()),
                egui::StrokeKind::Inside,
            );
            paint_wheel_ribs(p, rect);
            p.line_segment(
                [
                    Pos2::new(rect.left(), rect.center().y),
                    Pos2::new(rect.right(), rect.center().y),
                ],
                Stroke::new(1.0_f32, theme::border_strong()),
            );
            let y = rect.center().y - state.pitch_stick * (rect.height() * 0.40);
            let fill = Rect::from_min_max(
                Pos2::new(rect.left() + 3.0, y.min(rect.center().y)),
                Pos2::new(rect.right() - 3.0, y.max(rect.center().y)),
            );
            p.rect_filled(fill, CornerRadius::same(2), dim_accent(ACCENT_PIANO, 120));
            let thumb = Rect::from_center_size(
                Pos2::new(rect.center().x, y),
                Vec2::new(rect.width() - 6.0, 10.0),
            );
            p.rect_filled(thumb, CornerRadius::same(3), theme::text_primary());
            ui.label(
                egui::RichText::new(format!(
                    "P {:+.1}",
                    state.pitch_stick * f32::from(state.synth_ui.pstick_range[syn_layer.min(2)])
                ))
                .size(8.5)
                .monospace()
                .color(theme::text_secondary()),
            );
        },
    );
}

fn render_mod_wheel(ui: &mut Ui, state: &mut Stage4PanelState, audio: &AudioHandle) {
    ui.allocate_ui_with_layout(
        Vec2::new(62.0, 72.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(56.0, 52.0), Sense::click_and_drag());
            let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if resp.clicked() || resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    state.mod_wheel =
                        (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                    send_mod_wheel(audio, state.mod_wheel);
                }
            }
            let p = ui.painter();
            p.rect(
                rect,
                CornerRadius::same(5),
                theme::bg_inset(),
                Stroke::new(1.0_f32, theme::border_strong()),
                egui::StrokeKind::Inside,
            );
            paint_wheel_ribs(p, rect);
            let fill_h = state.mod_wheel * (rect.height() - 4.0);
            let fill = Rect::from_min_max(
                Pos2::new(rect.left() + 3.0, rect.bottom() - 2.0 - fill_h),
                Pos2::new(rect.right() - 3.0, rect.bottom() - 2.0),
            );
            p.rect_filled(fill, CornerRadius::same(2), dim_accent(ACCENT_MORPH, 125));
            let y = rect.bottom() - 6.0 - state.mod_wheel * (rect.height() - 12.0);
            let thumb = Rect::from_center_size(
                Pos2::new(rect.center().x, y),
                Vec2::new(rect.width() - 6.0, 10.0),
            );
            p.rect_filled(thumb, CornerRadius::same(3), theme::text_primary());
            ui.label(
                egui::RichText::new(format!("M {}%", (state.mod_wheel * 100.0).round() as u32))
                    .size(8.5)
                    .monospace()
                    .color(theme::text_secondary()),
            );
        },
    );
}

fn render_at_wheel(ui: &mut Ui, modern: &mut ModernUiState, audio: &AudioHandle) {
    ui.allocate_ui_with_layout(
        Vec2::new(62.0, 72.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(56.0, 52.0), Sense::click_and_drag());
            let resp = resp.on_hover_cursor(egui::CursorIcon::ResizeVertical);
            if resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    modern.aftertouch =
                        (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                    audio.send_keyboard_midi(MidiEvent::ChannelAftertouch {
                        channel: 0,
                        pressure: (modern.aftertouch * 127.0).round() as u8,
                    });
                }
            } else if resp.drag_stopped() {
                modern.aftertouch = 0.0;
                audio.send_keyboard_midi(MidiEvent::ChannelAftertouch {
                    channel: 0,
                    pressure: 0,
                });
            }
            let p = ui.painter();
            p.rect(
                rect,
                CornerRadius::same(5),
                theme::bg_inset(),
                Stroke::new(1.0_f32, theme::border_strong()),
                egui::StrokeKind::Inside,
            );
            paint_wheel_ribs(p, rect);
            let fill_h = modern.aftertouch * (rect.height() - 4.0);
            let fill = Rect::from_min_max(
                Pos2::new(rect.left() + 3.0, rect.bottom() - 2.0 - fill_h),
                Pos2::new(rect.right() - 3.0, rect.bottom() - 2.0),
            );
            p.rect_filled(fill, CornerRadius::same(2), dim_accent(ACCENT_SYNTH, 125));
            let y = rect.bottom() - 6.0 - modern.aftertouch * (rect.height() - 12.0);
            let thumb = Rect::from_center_size(
                Pos2::new(rect.center().x, y),
                Vec2::new(rect.width() - 6.0, 10.0),
            );
            p.rect_filled(thumb, CornerRadius::same(3), theme::text_primary());
            ui.label(
                egui::RichText::new(format!(
                    "AT {}%",
                    (modern.aftertouch * 100.0).round() as u32
                ))
                .size(8.5)
                .monospace()
                .color(theme::text_secondary()),
            );
        },
    );
}

fn render_xy_pad(ui: &mut Ui, state: &mut Stage4PanelState, audio: &AudioHandle, syn_layer: usize) {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(192.0, 74.0), Sense::click_and_drag());
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let nx = ((pos.x - rect.left()) / rect.width().max(1.0)).clamp(0.0, 1.0);
            let ny = (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
            state.pitch_stick = (nx - 0.5) * 2.0;
            state.mod_wheel = ny;
            send_pitch_bend(audio, state.pitch_stick);
            send_mod_wheel(audio, state.mod_wheel);
        }
    } else if resp.drag_stopped() {
        state.pitch_stick = 0.0;
        send_pitch_bend(audio, 0.0);
    }
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(5),
        theme::bg_inset(),
        Stroke::new(1.0_f32, theme::border_strong()),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [
            Pos2::new(rect.center().x, rect.top()),
            Pos2::new(rect.center().x, rect.bottom()),
        ],
        Stroke::new(1.0_f32, theme::border_subtle()),
    );
    p.line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, theme::border_subtle()),
    );
    let px = rect.center().x + state.pitch_stick * (rect.width() * 0.44);
    let py = rect.bottom() - 6.0 - state.mod_wheel * (rect.height() - 12.0);
    p.circle(
        Pos2::new(px, py),
        6.5,
        ACCENT_MORPH,
        Stroke::new(1.5_f32, theme::text_primary()),
    );
    p.text(
        rect.left_top() + Vec2::new(5.0, 3.0),
        Align2::LEFT_TOP,
        format!("MOD {}%", (state.mod_wheel * 100.0).round() as u32),
        FontId::monospace(8.0),
        TEXT_MUTED,
    );
    p.text(
        rect.right_bottom() + Vec2::new(-5.0, -3.0),
        Align2::RIGHT_BOTTOM,
        format!(
            "PITCH +-{}st",
            state.synth_ui.pstick_range[syn_layer.min(2)]
        ),
        FontId::monospace(8.0),
        TEXT_MUTED,
    );
}

fn render_zone_rail(ui: &mut Ui, state: &Stage4PanelState, modern: &ModernUiState, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 13.0), Sense::hover());
    let p = ui.painter();
    let org_on = state.organ_a_active || state.organ_b_active;
    let pno_on = state.piano_a_active || state.piano_b_active;
    let syn_on = state.synth_a_active || state.synth_b_active || state.synth_c_active;

    if !state.split_active {
        let mut parts: Vec<&str> = Vec::new();
        if org_on {
            parts.push("ORGAN");
        }
        if pno_on {
            parts.push("PIANO");
        }
        if syn_on {
            parts.push("SYNTH");
        }
        let lbl = if parts.is_empty() {
            "FULL KEYBED · NO ACTIVE LAYERS".to_string()
        } else {
            format!("FULL KEYBED · {}", parts.join(" + "))
        };
        let col = if pno_on {
            ACCENT_PIANO
        } else if org_on {
            ACCENT_ORGAN
        } else if syn_on {
            ACCENT_SYNTH
        } else {
            theme::border_strong()
        };
        p.rect_filled(rect, CornerRadius::same(2), col);
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(8.0),
            Color32::from_rgb(9, 11, 16),
        );
        return;
    }

    let sw = rect.width() / 4.0;
    for z in 0..4u8 {
        let bit = 1u8 << z;
        let has_org = org_on && (modern.kb.section_zones(Section::Organ) & bit) != 0;
        let has_pno = pno_on && (modern.kb.section_zones(Section::Piano) & bit) != 0;
        let has_syn = syn_on && (modern.kb.section_zones(Section::Synth) & bit) != 0;
        let mut parts: Vec<&str> = Vec::new();
        if has_pno {
            parts.push("PNO");
        }
        if has_syn {
            parts.push("SYN");
        }
        if has_org {
            parts.push("ORG");
        }
        let (lbl, col) = if parts.is_empty() {
            (format!("Z{} · OFF", z + 1), theme::border_strong())
        } else {
            let col = match (has_pno, has_syn, has_org) {
                (true, true, _) => ACCENT_PIANO,
                (true, false, true) => ACCENT_MORPH,
                (true, false, false) => ACCENT_PIANO,
                (false, true, false) => ACCENT_SYNTH,
                (false, false, true) => ACCENT_ORGAN,
                (false, true, true) => ACCENT_MORPH,
                (false, false, false) => theme::border_strong(),
            };
            (format!("Z{} · {}", z + 1, parts.join("+")), col)
        };
        let r = Rect::from_min_max(
            Pos2::new(rect.left() + z as f32 * sw, rect.top()),
            Pos2::new(rect.left() + (z + 1) as f32 * sw, rect.bottom()),
        );
        p.rect_filled(r, CornerRadius::same(2), col);
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            lbl,
            FontId::proportional(8.0),
            Color32::from_rgb(9, 11, 16),
        );
    }
}

fn is_black_note(midi: u8) -> bool {
    matches!(midi % 12, 1 | 3 | 6 | 8 | 10)
}

fn render_keybed(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    audio: &AudioHandle,
    width: f32,
    height: f32,
) {
    const FIRST: u8 = 36; // C2
    const LAST: u8 = 84; // C6
    const WHITES: usize = 29;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let white_w = rect.width() / WHITES as f32;
    let black_w = white_w * 0.60;
    let black_h = rect.height() * 0.60;

    let hit_note = |pos: Pos2| -> Option<(u8, u8)> {
        let rx = pos.x - rect.left();
        let ry = pos.y - rect.top();
        if rx < 0.0 || ry < 0.0 || rx > rect.width() || ry > rect.height() {
            return None;
        }
        let mut wi = 0usize;
        for m in FIRST..=LAST {
            if is_black_note(m) {
                let kx = wi as f32 * white_w - black_w * 0.5;
                if rx >= kx && rx <= kx + black_w && ry <= black_h {
                    let vel = (20.0 + (ry / black_h).clamp(0.0, 1.0) * 107.0).round() as u8;
                    return Some((m, vel));
                }
            } else {
                wi += 1;
            }
        }
        let idx = (rx / white_w).floor() as usize;
        let note = (FIRST..=LAST).filter(|&m| !is_black_note(m)).nth(idx)?;
        let vel = (20.0 + (ry / rect.height()).clamp(0.0, 1.0) * 107.0).round() as u8;
        Some((note, vel))
    };

    if resp.is_pointer_button_down_on() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            if let Some((note, vel)) = hit_note(pos) {
                if state.mouse_held_note != Some(note) {
                    if let Some(old) = state.mouse_held_note.take() {
                        audio.send_keyboard_midi(MidiEvent::NoteOff {
                            channel: 0,
                            note: old,
                            velocity: 0,
                        });
                    }
                    audio.send_keyboard_midi(MidiEvent::NoteOn {
                        channel: 0,
                        note,
                        velocity: vel,
                    });
                    state.mouse_held_note = Some(note);
                }
            }
        }
    } else if let Some(old) = state.mouse_held_note.take() {
        audio.send_keyboard_midi(MidiEvent::NoteOff {
            channel: 0,
            note: old,
            velocity: 0,
        });
    }

    let p = ui.painter();
    let tray_bg = if theme::is_light_mode() {
        Color32::from_rgb(148, 163, 184)
    } else {
        Color32::from_rgb(7, 9, 14)
    };
    p.rect_filled(rect, CornerRadius::same(5), tray_bg);

    // Helper for smooth vertical gradient quad inside a rect
    let paint_vgrad = |r: Rect, top_c: Color32, bot_c: Color32| {
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(r.left_top(), top_c);
        mesh.colored_vertex(r.right_top(), top_c);
        mesh.colored_vertex(r.right_bottom(), bot_c);
        mesh.colored_vertex(r.left_bottom(), bot_c);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(egui::Shape::mesh(mesh));
    };

    // White keys (3D ivory bevel, soft top shadow, tactile front lip, luminous pressed state)
    let key_top = rect.top() + 3.0;
    let mut wi = 0usize;
    for m in FIRST..=LAST {
        if !is_black_note(m) {
            let kr = Rect::from_min_max(
                Pos2::new(rect.left() + wi as f32 * white_w + 0.6, key_top),
                Pos2::new(
                    rect.left() + (wi + 1) as f32 * white_w - 0.6,
                    rect.bottom() - 1.5,
                ),
            );
            let active = state.mouse_held_note == Some(m)
                || state.midi_active_keys[usize::from(m)]
                || state.computer_kb.is_sounding(m);
            let cr = CornerRadius {
                nw: 0,
                ne: 0,
                sw: 4,
                se: 4,
            };
            if active {
                // Pressed key: recessed luminous sky-blue gradient + inner shadow
                p.rect_filled(kr, cr, Color32::from_rgb(14, 165, 233));
                paint_vgrad(
                    Rect::from_min_max(kr.min, Pos2::new(kr.right(), kr.bottom() - 3.0)),
                    Color32::from_rgb(56, 189, 248),
                    Color32::from_rgb(2, 132, 199),
                );
                paint_vgrad(
                    Rect::from_min_max(kr.min, Pos2::new(kr.right(), kr.top() + 8.0)),
                    Color32::from_black_alpha(55),
                    Color32::from_black_alpha(0),
                );
            } else {
                // Unpressed ivory key: bottom 3D thickness lip + smooth ivory face + top bevel shadow
                p.rect_filled(kr, cr, Color32::from_rgb(196, 205, 218));
                let face = Rect::from_min_max(kr.min, Pos2::new(kr.right(), kr.bottom() - 3.5));
                p.rect_filled(
                    face,
                    CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 3,
                        se: 3,
                    },
                    Color32::from_rgb(246, 249, 253),
                );
                paint_vgrad(
                    Rect::from_min_max(face.min, Pos2::new(face.right(), face.bottom() - 2.0)),
                    Color32::from_rgb(236, 241, 248),
                    Color32::from_rgb(252, 253, 255),
                );
                // Crisp subtle white specular line above the front lip
                p.line_segment(
                    [
                        Pos2::new(kr.left() + 1.5, face.bottom() - 0.5),
                        Pos2::new(kr.right() - 1.5, face.bottom() - 0.5),
                    ],
                    Stroke::new(1.0_f32, Color32::from_white_alpha(200)),
                );
                // Soft ambient shadow cast from top rail
                paint_vgrad(
                    Rect::from_min_max(kr.min, Pos2::new(kr.right(), kr.top() + 7.0)),
                    Color32::from_black_alpha(38),
                    Color32::from_black_alpha(0),
                );
            }
            if m % 12 == 0 {
                let oct = (m / 12) as i32 - 1;
                p.text(
                    Pos2::new(kr.center().x, kr.bottom() - 10.0),
                    Align2::CENTER_CENTER,
                    format!("C{oct}"),
                    FontId::monospace(8.0),
                    if active {
                        Color32::from_rgb(240, 249, 255)
                    } else {
                        Color32::from_rgb(100, 116, 139)
                    },
                );
            }
            wi += 1;
        }
    }

    // Classic Nord Stage crimson velvet felt strip along the top edge behind the keys
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(rect.left() + 1.0, rect.top() + 1.0),
            Pos2::new(rect.right() - 1.0, key_top + 0.5),
        ),
        CornerRadius {
            nw: 4,
            ne: 4,
            sw: 0,
            se: 0,
        },
        Color32::from_rgb(159, 18, 57),
    );

    // Black keys on top (realistic ebony casing, drop shadow, raised glossy top face & sloped front bevel)
    wi = 0;
    for m in FIRST..=LAST {
        if is_black_note(m) {
            let kx = rect.left() + wi as f32 * white_w - black_w * 0.5;
            let kr = Rect::from_min_max(
                Pos2::new(kx, key_top),
                Pos2::new(kx + black_w, rect.top() + black_h),
            );
            let active = state.mouse_held_note == Some(m)
                || state.midi_active_keys[usize::from(m)]
                || state.computer_kb.is_sounding(m);
            let cr = CornerRadius {
                nw: 0,
                ne: 0,
                sw: 3,
                se: 3,
            };
            // Soft realistic drop shadow cast onto white keys
            let sh_off = if active {
                Vec2::new(1.0, 1.5)
            } else {
                Vec2::new(2.0, 3.2)
            };
            p.rect_filled(kr.translate(sh_off), cr, Color32::from_black_alpha(68));

            if active {
                // Pressed ebony key: luminous violet/sky bevel
                p.rect(
                    kr,
                    cr,
                    Color32::from_rgb(88, 28, 135),
                    Stroke::new(1.0_f32, Color32::from_rgb(59, 7, 100)),
                    egui::StrokeKind::Inside,
                );
                let top_face = Rect::from_min_max(
                    Pos2::new(kr.left() + 2.0, kr.top() + 1.0),
                    Pos2::new(kr.right() - 2.0, kr.bottom() - 4.5),
                );
                paint_vgrad(
                    top_face,
                    Color32::from_rgb(192, 132, 252),
                    Color32::from_rgb(126, 34, 206),
                );
                p.line_segment(
                    [
                        Pos2::new(top_face.left(), top_face.bottom()),
                        Pos2::new(top_face.right(), top_face.bottom()),
                    ],
                    Stroke::new(1.0_f32, Color32::from_rgb(233, 213, 255)),
                );
            } else {
                // Unpressed ebony key: dark obsidian casing + raised satin top face + specular front bevel
                p.rect(
                    kr,
                    cr,
                    Color32::from_rgb(10, 13, 20),
                    Stroke::new(1.0_f32, Color32::from_rgb(4, 6, 10)),
                    egui::StrokeKind::Inside,
                );
                let top_face = Rect::from_min_max(
                    Pos2::new(kr.left() + 2.2, kr.top() + 1.0),
                    Pos2::new(kr.right() - 2.2, kr.bottom() - 6.5),
                );
                paint_vgrad(
                    top_face,
                    Color32::from_rgb(48, 56, 74),
                    Color32::from_rgb(18, 23, 34),
                );
                // Crisp specular front bevel highlight
                p.line_segment(
                    [
                        Pos2::new(top_face.left() + 0.5, top_face.bottom()),
                        Pos2::new(top_face.right() - 0.5, top_face.bottom()),
                    ],
                    Stroke::new(1.1_f32, Color32::from_rgb(82, 95, 122)),
                );
                // Subtle side highlights on the raised ebony cap
                p.line_segment(
                    [top_face.left_top(), top_face.left_bottom()],
                    Stroke::new(0.8_f32, Color32::from_white_alpha(24)),
                );
            }
        } else {
            wi += 1;
        }
    }

    // Crisp outer tray frame
    p.rect_stroke(
        rect,
        CornerRadius::same(5),
        Stroke::new(1.0_f32, theme::border_subtle()),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bend_range_chip_sets_the_synth_pitch_stick_range() {
        let (audio, rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        set_pstick_range(&mut state, &audio, 1, 7);
        assert_eq!(
            state.synth_ui.pstick_range,
            [2, 7, 2],
            "only layer B changes"
        );
        assert!(matches!(
            rx.try_recv(),
            Ok(AudioCommand::Synth(SynthEdit::PstickRange {
                layer: 1,
                semitones: 7
            }))
        ));
    }

    #[test]
    fn footer_renders_in_both_wheels_and_xy_modes() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        for mode in [ExprMode::Wheels, ExprMode::XyPad] {
            modern.expr_mode = mode;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    render_footer(ui, &mut state, &mut modern, &audio);
                });
            });
        }
    }
}
