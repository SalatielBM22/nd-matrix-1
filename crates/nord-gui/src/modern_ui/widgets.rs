//! Custom-painted modern pro-VST widgets (arc knobs, drawbars, faders, vector power icon,
//! M1 badge, live synth scope, and compressor gain-reduction meter).

use super::theme::{
    dim_accent, ACCENT_FX, ACCENT_MORPH, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, BG_INSET,
    BG_SURFACE_2, BG_SURFACE_3, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use std::f32::consts::PI;

/// Draws the obsidian-on-gradient rounded-square "M1" emblem.
pub fn m1_badge(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let p = ui.painter();
    let r = CornerRadius::same((size * 0.25).round() as u8);
    // Approximate 3-stop diagonal gradient with layered rounded fills.
    p.rect_filled(rect, r, ACCENT_SYNTH);
    let top_left = Rect::from_min_max(rect.min, rect.center() + Vec2::splat(size * 0.16));
    p.rect_filled(top_left, r, dim_accent(ACCENT_PIANO, 190));
    let bot_right = Rect::from_min_max(rect.center() - Vec2::splat(size * 0.10), rect.max);
    p.rect_filled(bot_right, r, dim_accent(ACCENT_ORGAN, 175));
    p.rect_stroke(
        rect,
        r,
        Stroke::new(1.0_f32, Color32::from_white_alpha(40)),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "M1",
        FontId::proportional(size * 0.44),
        Color32::from_rgb(9, 11, 16),
    );
}

/// Crisp vector-painted circular power button (no Unicode font alignment issues).
pub fn power_button(ui: &mut Ui, on: &mut bool, accent: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
    }
    let p = ui.painter();
    let c = rect.center();
    let bg = if *on {
        dim_accent(accent, 42)
    } else {
        BG_INSET
    };
    let stroke_c = if *on { accent } else { BORDER_STRONG };
    let icon_c = if *on { accent } else { TEXT_MUTED };
    p.circle(c, 9.5, bg, Stroke::new(1.1_f32, stroke_c));
    // Open arc (bottom ~270 deg) + top vertical stem.
    let r = 4.6;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let a = -PI * 0.25 + (i as f32 / 18.0) * (PI * 1.5);
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, icon_c)));
    p.line_segment(
        [Pos2::new(c.x, c.y - 5.4), Pos2::new(c.x, c.y - 0.8)],
        Stroke::new(1.7_f32, icon_c),
    );
    resp
}

/// Unified modern toggle/radio chip pill.
pub fn chip_button(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> Response {
    let fill = if active {
        dim_accent(accent, 44)
    } else {
        BG_SURFACE_2
    };
    let stroke = if active { accent } else { BORDER_SUBTLE };
    let text_color = if active { TEXT_PRIMARY } else { TEXT_SECONDARY };
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(9.5)
                .strong()
                .color(text_color),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CornerRadius::same(4))
        .min_size(Vec2::new(0.0, 19.0)),
    )
}

/// Serum-style rotary arc knob with vertical drag, double-click reset, baseline-aligned label,
/// and optional cyan morph highlight ring.
#[allow(clippy::too_many_arguments)]
pub fn arc_knob(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    default: f32,
    unit: &str,
    accent: Color32,
    diameter: f32,
    morph_highlight: bool,
) -> bool {
    let mut changed = false;
    ui.vertical(|ui| {
        ui.set_min_width(diameter.max(38.0));
        ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.y = 1.5;
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::splat(diameter), Sense::click_and_drag());
            if resp.dragged() {
                let delta = -resp.drag_delta().y / 120.0;
                let next = (*value + delta * (max - min)).clamp(min, max);
                if (next - *value).abs() > 1e-6 {
                    *value = next;
                    changed = true;
                }
            }
            if resp.double_clicked() && (*value - default).abs() > 1e-6 {
                *value = default;
                changed = true;
            }

            let norm = ((*value - min) / (max - min).max(1e-6)).clamp(0.0, 1.0);
            let c = rect.center();
            let r_track = diameter * 0.43;
            let r_body = diameter * 0.30;
            let start_a = -2.356_194_5_f32; // -135 deg from top
            let sweep = 4.712_389_f32; // 270 deg
            let cur_a = start_a + norm * sweep;
            let p = ui.painter();

            paint_arc(p, c, r_track, start_a, start_a + sweep, 2.5, BORDER_SUBTLE);
            if norm > 0.005 {
                paint_arc(p, c, r_track, start_a, cur_a, 2.5, accent);
            }
            if morph_highlight {
                paint_arc(
                    p,
                    c,
                    r_track + 2.8,
                    cur_a,
                    (cur_a + 1.0).min(start_a + sweep),
                    1.8,
                    ACCENT_MORPH,
                );
            }

            let body_fill = if resp.hovered() || resp.dragged() {
                BG_SURFACE_3
            } else {
                Color32::from_rgb(31, 38, 54)
            };
            p.circle(c, r_body, body_fill, Stroke::new(1.0_f32, BORDER_STRONG));

            let dir = Vec2::new(cur_a.sin(), -cur_a.cos());
            p.line_segment(
                [c + dir * (r_body * 0.25), c + dir * (r_body * 0.90)],
                Stroke::new(1.7_f32, TEXT_PRIMARY),
            );

            if !label.is_empty() {
                ui.label(
                    egui::RichText::new(label)
                        .size(8.5)
                        .strong()
                        .color(TEXT_SECONDARY),
                );
                let val_str = if max <= 1.01 && unit == "%" {
                    format!("{}%", (*value * 100.0).round() as i32)
                } else {
                    format!("{}{unit}", value.round() as i32)
                };
                ui.label(
                    egui::RichText::new(val_str)
                        .size(8.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            }
        });
    });
    changed
}

fn paint_arc(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    a0: f32,
    a1: f32,
    width: f32,
    color: Color32,
) {
    let steps = 22;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = a0 + (i as f32 / steps as f32) * (a1 - a0);
            Pos2::new(center.x + radius * a.sin(), center.y - radius * a.cos())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(width, color)));
}

/// Vertical glowing layer volume fader (`0.0..=1.0`).
pub fn vertical_fader(ui: &mut Ui, value: &mut f32, accent: Color32, height: f32) -> bool {
    let mut changed = false;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(18.0, height), Sense::click_and_drag());
    if resp.clicked() || resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let next = (1.0 - (pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
            if (next - *value).abs() > 1e-4 {
                *value = next;
                changed = true;
            }
        }
    }
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(4),
        BG_INSET,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );
    let fill_h = (*value * (rect.height() - 4.0)).max(0.0);
    let fill_rect = Rect::from_min_max(
        Pos2::new(rect.left() + 2.0, rect.bottom() - 2.0 - fill_h),
        Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
    );
    p.rect_filled(fill_rect, CornerRadius::same(2), dim_accent(accent, 215));
    let cap_y = (rect.bottom() - 4.0 - *value * (rect.height() - 8.0))
        .clamp(rect.top() + 4.0, rect.bottom() - 4.0);
    let cap = Rect::from_center_size(
        Pos2::new(rect.center().x, cap_y),
        Vec2::new(rect.width() - 4.0, 6.0),
    );
    p.rect_filled(cap, CornerRadius::same(2), TEXT_PRIMARY);
    changed
}

/// Top-down harmonic Organ drawbar (`0..=8`) with amber fill and footage label.
pub fn drawbar_slider(
    ui: &mut Ui,
    value: &mut u8,
    footage: &str,
    is_white: bool,
    height: f32,
) -> bool {
    let mut changed = false;
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        ui.label(
            egui::RichText::new(format!("{}", *value))
                .size(9.0)
                .monospace()
                .strong()
                .color(ACCENT_ORGAN),
        );
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(19.0, height), Sense::click_and_drag());
        if resp.clicked() || resp.dragged() {
            if let Some(pos) = resp.interact_pointer_pos() {
                let norm = ((pos.y - rect.top()) / rect.height().max(1.0)).clamp(0.0, 1.0);
                let next = (norm * 8.0).round() as u8;
                if next != *value {
                    *value = next;
                    changed = true;
                }
            }
        }
        let p = ui.painter();
        p.rect(
            rect,
            CornerRadius::same(4),
            BG_INSET,
            Stroke::new(1.0_f32, BORDER_SUBTLE),
            egui::StrokeKind::Inside,
        );
        let norm = (*value as f32) / 8.0;
        let fill_h = (norm * (rect.height() - 4.0)).max(2.0);
        let fill_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 3.0, rect.top() + 2.0),
            Pos2::new(rect.right() - 3.0, rect.top() + 2.0 + fill_h),
        );
        p.rect_filled(
            fill_rect,
            CornerRadius::same(2),
            dim_accent(ACCENT_ORGAN, 200),
        );
        let cap_y = (rect.top() + 5.0 + norm * (rect.height() - 10.0))
            .clamp(rect.top() + 5.0, rect.bottom() - 5.0);
        let cap = Rect::from_center_size(
            Pos2::new(rect.center().x, cap_y),
            Vec2::new(rect.width() - 4.0, 8.0),
        );
        let cap_col = if is_white {
            TEXT_PRIMARY
        } else {
            Color32::from_rgb(71, 85, 105)
        };
        p.rect_filled(cap, CornerRadius::same(2), cap_col);
        ui.label(
            egui::RichText::new(footage)
                .size(8.0)
                .monospace()
                .color(TEXT_MUTED),
        );
    });
    changed
}

/// Serum-style live Synth oscillator + LP filter response scope.
pub fn synth_scope(ui: &mut Ui, cutoff: f32, resonance: f32, shape: f32, title: &str) {
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(5),
        BG_INSET,
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        egui::StrokeKind::Inside,
    );

    let cut = cutoff.clamp(0.0, 1.0);
    let res = resonance.clamp(0.0, 1.0);
    let shp = shape.clamp(0.0, 1.0);
    let n = 64;

    // Background oscillator waveform
    let osc_pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let t = u * PI * 6.0;
            let saw = 2.0 * (t / (2.0 * PI) - (0.5 + t / (2.0 * PI)).floor());
            let wave = saw * (0.4 + shp * 0.6) + t.sin() * (0.6 - shp * 0.4);
            Pos2::new(
                rect.left() + 4.0 + u * (rect.width() - 8.0),
                rect.center().y - wave * (rect.height() * 0.26),
            )
        })
        .collect();
    p.add(egui::Shape::line(
        osc_pts,
        Stroke::new(1.2_f32, dim_accent(ACCENT_SYNTH, 110)),
    ));

    // Filter cutoff + resonance curve
    let cut_x = 0.14 + cut * 0.76;
    let flt_pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let u = i as f32 / n as f32;
            let nx = u / cut_x;
            let bump = (-((nx - 0.98) * 8.0).powi(2)).exp() * res * (rect.height() * 0.34);
            let y = if nx < 1.0 {
                rect.top() + rect.height() * 0.48 - bump
            } else {
                (rect.top() + rect.height() * 0.48 - bump
                    + (nx - 1.0).powf(1.35) * rect.height() * 1.1)
                    .min(rect.bottom() - 3.0)
            };
            Pos2::new(rect.left() + 4.0 + u * (rect.width() - 8.0), y)
        })
        .collect();
    p.add(egui::Shape::line(
        flt_pts,
        Stroke::new(1.8_f32, Color32::from_rgb(192, 132, 252)),
    ));

    p.text(
        rect.left_top() + Vec2::new(6.0, 4.0),
        Align2::LEFT_TOP,
        title,
        FontId::monospace(8.5),
        dim_accent(TEXT_PRIMARY, 180),
    );
    let hz = (80.0 * 200.0_f32.powf(cut)).round() as u32;
    let hz_txt = if hz >= 1000 {
        format!("{:.1} kHz", hz as f32 / 1000.0)
    } else {
        format!("{hz} Hz")
    };
    p.text(
        rect.right_top() + Vec2::new(-6.0, 4.0),
        Align2::RIGHT_TOP,
        format!("LP24 · {hz_txt} · RES {}%", (res * 100.0).round() as u32),
        FontId::monospace(8.5),
        dim_accent(TEXT_PRIMARY, 180),
    );
}

/// FabFilter-style horizontal Gain Reduction meter for the Comp FX card.
pub fn gain_reduction_meter(ui: &mut Ui, amount: f32) {
    let gr = amount.clamp(0.0, 1.0);
    egui::Frame::NONE
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("GAIN RED")
                        .size(8.0)
                        .strong()
                        .color(TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("-{:.1} dB", gr * 12.0))
                            .size(8.5)
                            .monospace()
                            .color(ACCENT_FX),
                    );
                });
            });
            let w = ui.available_width().max(40.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 7.0), Sense::hover());
            let p = ui.painter();
            p.rect_filled(rect, CornerRadius::same(3), Color32::from_rgb(20, 25, 37));
            let fw = rect.width() * gr;
            let fill = Rect::from_min_max(Pos2::new(rect.right() - fw, rect.top()), rect.max);
            p.rect_filled(fill, CornerRadius::same(2), ACCENT_FX);
            ui.horizontal(|ui| {
                for s in ["-12", "-6", "-3", "0 dB"] {
                    ui.label(
                        egui::RichText::new(s)
                            .size(7.5)
                            .monospace()
                            .color(TEXT_MUTED),
                    );
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widgets_render_cleanly_in_headless_egui() {
        let ctx = egui::Context::default();
        let mut on = true;
        let mut knob = 0.5_f32;
        let mut fader = 0.7_f32;
        let mut db = 6_u8;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                m1_badge(ui, 24.0);
                power_button(ui, &mut on, ACCENT_ORGAN);
                chip_button(ui, "B3", true, ACCENT_ORGAN);
                arc_knob(
                    ui,
                    "Cutoff",
                    &mut knob,
                    0.0,
                    1.0,
                    0.5,
                    "%",
                    ACCENT_SYNTH,
                    30.0,
                    true,
                );
                vertical_fader(ui, &mut fader, ACCENT_PIANO, 70.0);
                drawbar_slider(ui, &mut db, "8'", true, 70.0);
                synth_scope(ui, 0.6, 0.25, 0.5, "ANALOG");
                gain_reduction_meter(ui, 0.3);
            });
        });
        assert!(on);
        assert_eq!(db, 6);
    }
}
