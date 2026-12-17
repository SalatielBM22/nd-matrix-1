//! Collapsible Performance Footer: ergonomic Pitch/Mod/AT Wheels, 2D XY Pad,
//! 4-zone Split Rail, and velocity-sensitive on-screen Keybed.

use super::state::{ExprMode, ModernUiState};
use super::theme::{
    dim_accent, ACCENT_MORPH, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, BG_INSET, BG_SURFACE,
    BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use super::widgets::chip_button;
use crate::audio::AudioHandle;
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
                "Show Keys ^"
            } else {
                "Hide Keys v"
            };
            if chip_button(ui, lbl, !modern.keybed_collapsed, ACCENT_PIANO).clicked() {
                modern.keybed_collapsed = !modern.keybed_collapsed;
            }
        });
    });

    if modern.keybed_collapsed {
        return;
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        // Left: Ergonomic Expression Module (Wheels <-> 2D XY Pad)
        egui::Frame::NONE
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(7, 5))
            .show(ui, |ui| {
                ui.set_width(206.0);
                ui.set_height(98.0);
                ui.horizontal(|ui| {
                    if chip_button(
                        ui,
                        "Wheels",
                        modern.expr_mode == ExprMode::Wheels,
                        ACCENT_PIANO,
                    )
                    .clicked()
                    {
                        modern.expr_mode = ExprMode::Wheels;
                    }
                    if chip_button(
                        ui,
                        "XY Pad",
                        modern.expr_mode == ExprMode::XyPad,
                        ACCENT_MORPH,
                    )
                    .clicked()
                    {
                        modern.expr_mode = ExprMode::XyPad;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        for st in [12u8, 7, 2] {
                            if chip_button(
                                ui,
                                &format!("+-{st}"),
                                modern.bend_range_st == st,
                                ACCENT_PIANO,
                            )
                            .clicked()
                            {
                                modern.bend_range_st = st;
                            }
                        }
                    });
                });

                match modern.expr_mode {
                    ExprMode::Wheels => {
                        ui.horizontal(|ui| {
                            render_pitch_wheel(ui, state, modern, audio);
                            render_mod_wheel(ui, state, audio);
                            render_at_wheel(ui, modern, audio);
                        });
                    }
                    ExprMode::XyPad => {
                        render_xy_pad(ui, state, modern, audio);
                    }
                }
            });

        // Right: 4-Zone Split Rail + Interactive Keybed (C2..C6)
        ui.vertical(|ui| {
            let w = ui.available_width().max(200.0);
            render_zone_rail(ui, w);
            ui.add_space(3.0);
            render_keybed(ui, state, audio, w, 86.0);
        });
    });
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

fn render_pitch_wheel(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &ModernUiState,
    audio: &AudioHandle,
) {
    ui.vertical_centered(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(60.0, 62.0), Sense::click_and_drag());
        if resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let norm = (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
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
            BG_INSET,
            Stroke::new(1.0_f32, BORDER_STRONG),
            egui::StrokeKind::Inside,
        );
        p.line_segment(
            [
                Pos2::new(rect.left(), rect.center().y),
                Pos2::new(rect.right(), rect.center().y),
            ],
            Stroke::new(1.0_f32, BORDER_STRONG),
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
        p.rect_filled(thumb, CornerRadius::same(3), TEXT_PRIMARY);
        ui.label(
            egui::RichText::new(format!(
                "P {:+.1}",
                state.pitch_stick * f32::from(modern.bend_range_st)
            ))
            .size(8.5)
            .monospace()
            .color(TEXT_SECONDARY),
        );
    });
}

fn render_mod_wheel(ui: &mut Ui, state: &mut Stage4PanelState, audio: &AudioHandle) {
    ui.vertical_centered(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(60.0, 62.0), Sense::click_and_drag());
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
            BG_INSET,
            Stroke::new(1.0_f32, BORDER_STRONG),
            egui::StrokeKind::Inside,
        );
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
        p.rect_filled(thumb, CornerRadius::same(3), TEXT_PRIMARY);
        ui.label(
            egui::RichText::new(format!("M {}%", (state.mod_wheel * 100.0).round() as u32))
                .size(8.5)
                .monospace()
                .color(TEXT_SECONDARY),
        );
    });
}

fn render_at_wheel(ui: &mut Ui, modern: &mut ModernUiState, audio: &AudioHandle) {
    ui.vertical_centered(|ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(60.0, 62.0), Sense::click_and_drag());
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
            BG_INSET,
            Stroke::new(1.0_f32, BORDER_STRONG),
            egui::StrokeKind::Inside,
        );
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
        p.rect_filled(thumb, CornerRadius::same(3), TEXT_PRIMARY);
        ui.label(
            egui::RichText::new(format!(
                "AT {}%",
                (modern.aftertouch * 100.0).round() as u32
            ))
            .size(8.5)
            .monospace()
            .color(TEXT_SECONDARY),
        );
    });
}

fn render_xy_pad(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &ModernUiState,
    audio: &AudioHandle,
) {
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
        BG_INSET,
        Stroke::new(1.0_f32, BORDER_STRONG),
        egui::StrokeKind::Inside,
    );
    p.line_segment(
        [
            Pos2::new(rect.center().x, rect.top()),
            Pos2::new(rect.center().x, rect.bottom()),
        ],
        Stroke::new(1.0_f32, BORDER_SUBTLE),
    );
    p.line_segment(
        [
            Pos2::new(rect.left(), rect.center().y),
            Pos2::new(rect.right(), rect.center().y),
        ],
        Stroke::new(1.0_f32, BORDER_SUBTLE),
    );
    let px = rect.center().x + state.pitch_stick * (rect.width() * 0.44);
    let py = rect.bottom() - 6.0 - state.mod_wheel * (rect.height() - 12.0);
    p.circle(
        Pos2::new(px, py),
        6.5,
        ACCENT_MORPH,
        Stroke::new(1.5_f32, TEXT_PRIMARY),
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
        format!("PITCH +-{}st", modern.bend_range_st),
        FontId::monospace(8.0),
        TEXT_MUTED,
    );
}

fn render_zone_rail(ui: &mut Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 13.0), Sense::hover());
    let p = ui.painter();
    let segs = [
        ("Z1 · SYNTH", ACCENT_SYNTH),
        ("Z2 · PIANO+SYN", ACCENT_PIANO),
        ("Z3 · PIANO+ORG", ACCENT_MORPH),
        ("Z4 · ORGAN", ACCENT_ORGAN),
    ];
    let sw = rect.width() / 4.0;
    for (i, (lbl, col)) in segs.iter().enumerate() {
        let r = Rect::from_min_max(
            Pos2::new(rect.left() + i as f32 * sw, rect.top()),
            Pos2::new(rect.left() + (i + 1) as f32 * sw, rect.bottom()),
        );
        p.rect_filled(r, CornerRadius::same(2), *col);
        p.text(
            r.center(),
            Align2::CENTER_CENTER,
            *lbl,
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
    let white_w = rect.width() / WHITES as f32;
    let black_w = white_w * 0.64;
    let black_h = rect.height() * 0.58;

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
    p.rect_filled(rect, CornerRadius::same(5), Color32::from_rgb(6, 8, 12));

    // White keys
    let mut wi = 0usize;
    for m in FIRST..=LAST {
        if !is_black_note(m) {
            let kr = Rect::from_min_max(
                Pos2::new(rect.left() + wi as f32 * white_w + 0.5, rect.top() + 1.0),
                Pos2::new(
                    rect.left() + (wi + 1) as f32 * white_w - 0.5,
                    rect.bottom() - 1.0,
                ),
            );
            let active = state.mouse_held_note == Some(m) || state.midi_active_keys[usize::from(m)];
            let col = if active {
                ACCENT_PIANO
            } else {
                Color32::from_rgb(232, 238, 246)
            };
            p.rect_filled(kr, CornerRadius::same(2), col);
            if m % 12 == 0 {
                let oct = (m / 12) as i32 - 1;
                p.text(
                    Pos2::new(kr.center().x, kr.bottom() - 6.0),
                    Align2::CENTER_CENTER,
                    format!("C{oct}"),
                    FontId::monospace(8.0),
                    TEXT_MUTED,
                );
            }
            wi += 1;
        }
    }
    // Black keys on top
    wi = 0;
    for m in FIRST..=LAST {
        if is_black_note(m) {
            let kx = rect.left() + wi as f32 * white_w - black_w * 0.5;
            let kr = Rect::from_min_max(
                Pos2::new(kx, rect.top() + 1.0),
                Pos2::new(kx + black_w, rect.top() + black_h),
            );
            let active = state.mouse_held_note == Some(m) || state.midi_active_keys[usize::from(m)];
            let col = if active {
                ACCENT_SYNTH
            } else {
                Color32::from_rgb(22, 28, 40)
            };
            p.rect(
                kr,
                CornerRadius::same(2),
                col,
                Stroke::new(1.0_f32, Color32::from_rgb(9, 11, 16)),
                egui::StrokeKind::Inside,
            );
        } else {
            wi += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
