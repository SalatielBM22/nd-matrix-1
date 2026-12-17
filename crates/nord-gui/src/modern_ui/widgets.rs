//! Custom-painted modern pro-VST widgets (arc knobs, drawbars, faders, vector power icon,
//! M1 badge, live synth scope, and compressor gain-reduction meter).

use super::theme::{
    self, dim_accent, m1_gradient_rgba, ACCENT_FX, ACCENT_GOLD, ACCENT_MORPH, ACCENT_ORGAN,
    ACCENT_SYNTH, TEXT_MUTED,
};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
use std::f32::consts::PI;

/// Draws the HTML-matched `.brand-mark` emblem: smooth diagonal sky->violet->amber
/// rounded-square texture + crisp anti-aliased bold obsidian `"M1"` typography.
pub fn m1_badge(ui: &mut Ui, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let tex_id = egui::Id::new("nd_m1_grad_texture_v4");
    let tex: egui::TextureHandle = ui
        .ctx()
        .data(|d| d.get_temp::<egui::TextureHandle>(tex_id))
        .unwrap_or_else(|| {
            let pixels = m1_gradient_rgba(128);
            let img = egui::ColorImage::from_rgba_unmultiplied([128, 128], &pixels);
            let handle = ui
                .ctx()
                .load_texture("nd_m1_grad_v4", img, egui::TextureOptions::LINEAR);
            ui.ctx().data_mut(|d| d.insert_temp(tex_id, handle.clone()));
            handle
        });
    let p = ui.painter();
    p.image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
        Color32::WHITE,
    );
    // Crisp anti-aliased bold "M1" matching CSS `.brand-mark` (font-weight: 800, 10px/24px)
    let font = FontId::proportional(size * 0.44);
    let ink = Color32::from_rgb(9, 11, 16);
    let c = rect.center();
    p.text(c, Align2::CENTER_CENTER, "M1", font.clone(), ink);
    p.text(
        Pos2::new(c.x + 0.55, c.y),
        Align2::CENTER_CENTER,
        "M1",
        font,
        ink,
    );
}

/// Crisp vector-painted circular power button (no Unicode font alignment issues).
pub fn power_button(ui: &mut Ui, on: &mut bool, accent: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Toggle section power on/off");
    if resp.clicked() {
        *on = !*on;
    }
    let p = ui.painter();
    let c = rect.center();
    let bg = if *on {
        dim_accent(accent, 42)
    } else {
        theme::bg_inset()
    };
    let stroke_c = if *on { accent } else { theme::border_strong() };
    let icon_c = if *on { accent } else { TEXT_MUTED };
    p.circle(c, 10.0, bg, Stroke::new(1.2_f32, stroke_c));
    // Open arc (bottom ~270 deg) + top vertical stem.
    let r = 4.8;
    let pts: Vec<Pos2> = (0..=18)
        .map(|i| {
            let a = -PI * 0.25 + (i as f32 / 18.0) * (PI * 1.5);
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.6_f32, icon_c)));
    p.line_segment(
        [Pos2::new(c.x, c.y - 5.6), Pos2::new(c.x, c.y - 0.8)],
        Stroke::new(1.7_f32, icon_c),
    );
    resp
}

/// Compact 18x18 power toggle sized to match row button height (VIB/CHOR, PERCUSSION).
pub fn mini_power_button(ui: &mut Ui, on: &mut bool, accent: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *on = !*on;
    }
    let p = ui.painter();
    let c = rect.center();
    let bg = if *on {
        dim_accent(accent, 42)
    } else {
        theme::bg_inset()
    };
    let stroke_c = if *on { accent } else { theme::border_strong() };
    let icon_c = if *on { accent } else { TEXT_MUTED };
    p.circle(c, 8.2, bg, Stroke::new(1.1_f32, stroke_c));
    let r = 3.8;
    let pts: Vec<Pos2> = (0..=14)
        .map(|i| {
            let a = -PI * 0.25 + (i as f32 / 14.0) * (PI * 1.5);
            Pos2::new(c.x + r * a.cos(), c.y + r * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.4_f32, icon_c)));
    p.line_segment(
        [Pos2::new(c.x, c.y - 4.5), Pos2::new(c.x, c.y - 0.6)],
        Stroke::new(1.5_f32, icon_c),
    );
    resp
}

/// Crisp 6px circular LED status dot (matches HTML FX/Morph card header dots).
pub fn led_dot(ui: &mut Ui, on: bool, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    let c = rect.center();
    let fill = if on {
        accent
    } else {
        Color32::from_rgb(51, 65, 85)
    };
    if on {
        ui.painter().circle_filled(c, 4.0, dim_accent(accent, 55));
    }
    ui.painter().circle_filled(c, 2.7, fill);
}

/// Vector-painted 5-point Star favorite toggle button (no ASCII '*' / 'o').
pub fn star_button(ui: &mut Ui, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let bg = if active {
        dim_accent(ACCENT_GOLD, 30)
    } else if resp.hovered() {
        theme::bg_surface_3()
    } else {
        theme::bg_surface_2()
    };
    let border = if active {
        ACCENT_GOLD
    } else {
        theme::border_subtle()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let mut pts = Vec::with_capacity(10);
    for i in 0..10 {
        let a = -PI * 0.5 + (i as f32) * (PI / 5.0);
        let r = if i % 2 == 0 { 6.2 } else { 2.7 };
        pts.push(Pos2::new(c.x + r * a.cos(), c.y + r * a.sin()));
    }
    if active {
        p.add(egui::Shape::convex_polygon(
            pts.clone(),
            ACCENT_GOLD,
            Stroke::NONE,
        ));
    }
    pts.push(pts[0]);
    p.add(egui::Shape::line(
        pts,
        Stroke::new(1.2_f32, if active { ACCENT_GOLD } else { TEXT_MUTED }),
    ));
    resp
}

/// Vector-painted crisp Close (×) button (no ASCII 'X' anywhere in the UI).
pub fn close_icon_button(ui: &mut Ui) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let bg = if resp.hovered() {
        theme::bg_surface_3()
    } else {
        theme::bg_surface_2()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(1.0_f32, theme::border_subtle()),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let fg = if resp.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    let d = 4.2;
    p.line_segment(
        [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
        Stroke::new(1.6_f32, fg),
    );
    p.line_segment(
        [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
        Stroke::new(1.6_f32, fg),
    );
    resp
}

/// Vector-painted 8-tooth Gear button for Settings (matches HTML top-bar gear icon).
pub fn gear_button(ui: &mut Ui, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let bg = if active || resp.hovered() {
        theme::bg_surface_3()
    } else {
        theme::bg_surface_2()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(
            1.0_f32,
            if active {
                theme::text_primary()
            } else {
                theme::border_subtle()
            },
        ),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let fg = if active || resp.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    for i in 0..8 {
        let a = (i as f32) * (PI / 4.0);
        let p0 = Pos2::new(c.x + 4.3 * a.cos(), c.y + 4.3 * a.sin());
        let p1 = Pos2::new(c.x + 6.4 * a.cos(), c.y + 6.4 * a.sin());
        p.line_segment([p0, p1], Stroke::new(1.7_f32, fg));
    }
    p.circle_stroke(c, 4.2, Stroke::new(1.5_f32, fg));
    p.circle_stroke(c, 1.8, Stroke::new(1.1_f32, fg));
    resp
}

/// Crisp vector-painted left/right triangle stepper button (prev/next preset).
pub fn step_arrow_button(ui: &mut Ui, right: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let bg = if resp.hovered() {
        theme::bg_surface_3()
    } else {
        theme::bg_surface_2()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(1.0_f32, theme::border_subtle()),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let fg = if resp.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    let pts = if right {
        vec![
            Pos2::new(c.x - 2.5, c.y - 4.0),
            Pos2::new(c.x + 3.5, c.y),
            Pos2::new(c.x - 2.5, c.y + 4.0),
        ]
    } else {
        vec![
            Pos2::new(c.x + 2.5, c.y - 4.0),
            Pos2::new(c.x - 3.5, c.y),
            Pos2::new(c.x + 2.5, c.y + 4.0),
        ]
    };
    p.add(egui::Shape::convex_polygon(pts, fg, Stroke::NONE));
    resp
}

/// Crisp vector-painted Undo curved arrow button (matches HTML top-bar undo icon).
pub fn undo_icon_button(ui: &mut Ui) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let bg = if resp.hovered() {
        theme::bg_surface_3()
    } else {
        theme::bg_surface_2()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(1.0_f32, theme::border_subtle()),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let fg = if resp.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    let arc: Vec<Pos2> = (0..=10)
        .map(|i| {
            let a = -PI * 0.85 + (i as f32 / 10.0) * (PI * 0.95);
            Pos2::new(c.x + 1.0 + 4.2 * a.cos(), c.y + 1.2 + 4.2 * a.sin())
        })
        .collect();
    p.add(egui::Shape::line(arc, Stroke::new(1.6_f32, fg)));
    p.line_segment(
        [
            Pos2::new(c.x - 4.2, c.y - 2.0),
            Pos2::new(c.x - 1.5, c.y - 4.2),
        ],
        Stroke::new(1.5_f32, fg),
    );
    p.line_segment(
        [
            Pos2::new(c.x - 4.2, c.y - 2.0),
            Pos2::new(c.x - 1.2, c.y - 0.5),
        ],
        Stroke::new(1.5_f32, fg),
    );
    resp
}

/// HTML-matched stadium capsule Morph pill with cyan LED dot, label, and live mini level bar.
pub fn morph_capsule_pill(
    ui: &mut Ui,
    label: &str,
    active: bool,
    assigning: bool,
    level: f32,
) -> Response {
    let w = 104.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 22.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if assigning {
        dim_accent(ACCENT_MORPH, 48)
    } else if active {
        dim_accent(ACCENT_MORPH, 22)
    } else {
        theme::bg_inset()
    };
    let border = if assigning {
        ACCENT_MORPH
    } else if active || resp.hovered() {
        dim_accent(ACCENT_MORPH, 150)
    } else {
        theme::border_subtle()
    };
    p.rect(
        rect,
        CornerRadius::same(11),
        fill,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    // Cyan LED dot
    p.circle_filled(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        2.7,
        ACCENT_MORPH,
    );
    // Label
    p.text(
        Pos2::new(rect.left() + 18.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(10.0),
        if assigning || active {
            theme::text_primary()
        } else {
            theme::text_secondary()
        },
    );
    // Mini horizontal level track + cyan bar on right
    let bar = Rect::from_min_size(
        Pos2::new(rect.right() - 25.0, rect.center().y - 1.5),
        Vec2::new(17.0, 3.0),
    );
    let track_bg = if theme::is_light_mode() {
        Color32::from_rgb(203, 213, 225)
    } else {
        Color32::from_rgb(35, 44, 62)
    };
    p.rect_filled(bar, CornerRadius::same(1), track_bg);
    let fill_w = (level.clamp(0.0, 1.0) * bar.width()).max(if active { 4.0 } else { 0.0 });
    if fill_w > 0.5 {
        p.rect_filled(
            Rect::from_min_size(bar.min, Vec2::new(fill_w, 3.0)),
            CornerRadius::same(1),
            ACCENT_MORPH,
        );
    }
    resp
}

/// Vector-painted rounded icon badge with a music-note glyph (Piano empty state).
pub fn music_note_badge(ui: &mut Ui, accent: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(8),
        dim_accent(accent, 24),
        Stroke::new(1.0_f32, dim_accent(accent, 90)),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    // Stem + flag + notehead
    p.line_segment(
        [
            Pos2::new(c.x + 2.0, c.y - 7.0),
            Pos2::new(c.x + 2.0, c.y + 5.5),
        ],
        Stroke::new(1.8_f32, accent),
    );
    p.line_segment(
        [
            Pos2::new(c.x + 2.0, c.y - 7.0),
            Pos2::new(c.x + 7.5, c.y - 4.0),
        ],
        Stroke::new(1.8_f32, accent),
    );
    p.circle_filled(Pos2::new(c.x - 1.5, c.y + 6.0), 3.4, accent);
}

/// Sleek HTML-matched dropdown selector (dark BG_INSET pill, left-aligned text, thin right
/// vector chevron — replaces egui's chunky default white-triangle ComboBox).
pub fn modern_select<T: PartialEq + Copy>(
    ui: &mut Ui,
    id: &str,
    current: &mut T,
    options: &[(&str, T)],
    width: f32,
    accent: Color32,
) -> bool {
    let mut changed = false;
    let popup_id = ui.make_persistent_id(id);
    let current_label = options
        .iter()
        .find(|(_, v)| v == current)
        .map(|(l, _)| *l)
        .unwrap_or("—");

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 24.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    let is_open = ui.memory(|m| m.is_popup_open(popup_id));
    let p = ui.painter();
    let border = if is_open || resp.hovered() {
        accent
    } else {
        theme::border_strong()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        theme::bg_inset(),
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    p.text(
        Pos2::new(rect.left() + 8.0, rect.center().y),
        Align2::LEFT_CENTER,
        current_label,
        FontId::proportional(10.5),
        theme::text_primary(),
    );
    // Thin crisp right-aligned vector chevron (flips UP when popup is open, matching HTML)
    let cx = rect.right() - 9.0;
    let cy = rect.center().y;
    let chev = if is_open {
        vec![
            Pos2::new(cx - 3.0, cy + 1.5),
            Pos2::new(cx, cy - 1.5),
            Pos2::new(cx + 3.0, cy + 1.5),
        ]
    } else {
        vec![
            Pos2::new(cx - 3.0, cy - 1.3),
            Pos2::new(cx, cy + 1.7),
            Pos2::new(cx + 3.0, cy - 1.3),
        ]
    };
    p.add(egui::Shape::line(
        chev,
        Stroke::new(
            1.3_f32,
            if is_open {
                crate::modern_ui::theme::ACCENT_PIANO
            } else {
                TEXT_MUTED
            },
        ),
    ));

    egui::popup_below_widget(
        ui,
        popup_id,
        &resp,
        egui::PopupCloseBehavior::CloseOnClick,
        |ui| {
            let pop_w = width.max(122.0);
            ui.set_min_width(pop_w);
            ui.spacing_mut().item_spacing.y = 2.0;
            let sel_accent = crate::modern_ui::theme::ACCENT_PIANO;
            for (lbl, val) in options {
                let selected = *val == *current;
                let (row_rect, row_resp) =
                    ui.allocate_exact_size(Vec2::new(pop_w, 24.0), Sense::click());
                let row_resp = row_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let rp = ui.painter();
                let fill = if selected {
                    dim_accent(sel_accent, 36)
                } else if row_resp.hovered() {
                    theme::bg_surface_2()
                } else {
                    Color32::TRANSPARENT
                };
                if fill != Color32::TRANSPARENT {
                    rp.rect_filled(row_rect, CornerRadius::same(5), fill);
                }
                rp.text(
                    Pos2::new(row_rect.left() + 9.0, row_rect.center().y),
                    Align2::LEFT_CENTER,
                    *lbl,
                    FontId::proportional(11.0),
                    if selected {
                        sel_accent
                    } else if row_resp.hovered() {
                        theme::text_primary()
                    } else {
                        theme::text_secondary()
                    },
                );
                if selected {
                    let rx = row_rect.right() - 12.0;
                    let ry = row_rect.center().y;
                    rp.add(egui::Shape::line(
                        vec![
                            Pos2::new(rx - 3.5, ry),
                            Pos2::new(rx - 1.0, ry + 2.8),
                            Pos2::new(rx + 4.0, ry - 3.0),
                        ],
                        Stroke::new(1.5_f32, sel_accent),
                    ));
                }
                if row_resp.clicked() {
                    if !selected {
                        *current = *val;
                        changed = true;
                    }
                    ui.memory_mut(|m| m.close_popup());
                }
            }
        },
    );
    changed
}

/// Vector-painted Sun / Moon Dark<->Light theme toggle button (24x24, matches top-bar icons).
pub fn theme_toggle_button(ui: &mut Ui, light_mode: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(if light_mode {
            "Switch to Dark Obsidian theme"
        } else {
            "Switch to Studio Light theme"
        });
    let p = ui.painter();
    let bg = if resp.hovered() {
        crate::modern_ui::theme::bg_surface_3()
    } else {
        crate::modern_ui::theme::bg_surface_2()
    };
    let border = if resp.hovered() {
        crate::modern_ui::theme::border_strong()
    } else {
        crate::modern_ui::theme::border_subtle()
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        bg,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    if light_mode {
        // Crescent Moon icon (click to switch to Dark mode)
        let ink = Color32::from_rgb(51, 65, 85);
        p.circle_filled(c, 5.2, ink);
        p.circle_filled(Pos2::new(c.x + 2.6, c.y - 1.8), 4.4, bg);
    } else {
        // Sun icon with 8 crisp rays (click to switch to Light mode)
        let sun_c = Color32::from_rgb(251, 191, 36);
        p.circle_stroke(c, 3.3, Stroke::new(1.3_f32, sun_c));
        for i in 0..8 {
            let a = (i as f32) * (PI / 4.0);
            let p1 = Pos2::new(c.x + 5.2 * a.cos(), c.y + 5.2 * a.sin());
            let p2 = Pos2::new(c.x + 7.2 * a.cos(), c.y + 7.2 * a.sin());
            p.line_segment([p1, p2], Stroke::new(1.25_f32, sun_c));
        }
    }
    resp
}

/// Unified modern toggle/radio chip pill matching HTML `.chip` (adapts to Dark & Light themes).
pub fn chip_button(ui: &mut Ui, label: &str, active: bool, accent: Color32) -> Response {
    let light = crate::modern_ui::theme::is_light_mode();
    let fill = if active {
        let base = if light { (255, 255, 255) } else { (21, 25, 36) };
        let blend =
            |b: u8, ac: u8| -> u8 { ((b as f32) * 0.82 + (ac as f32) * 0.18).round() as u8 };
        Color32::from_rgb(
            blend(base.0, accent.r()),
            blend(base.1, accent.g()),
            blend(base.2, accent.b()),
        )
    } else {
        crate::modern_ui::theme::bg_surface_2()
    };
    let stroke = if active {
        accent
    } else {
        crate::modern_ui::theme::border_subtle()
    };
    let text_color = if active {
        if light {
            let deepen = |c: u8| -> u8 { ((c as f32) * 0.62).round() as u8 };
            Color32::from_rgb(deepen(accent.r()), deepen(accent.g()), deepen(accent.b()))
        } else {
            let lift = |c: u8| -> u8 { ((c as f32) * 0.58 + 255.0 * 0.42).round() as u8 };
            Color32::from_rgb(lift(accent.r()), lift(accent.g()), lift(accent.b()))
        }
    } else {
        crate::modern_ui::theme::text_secondary()
    };
    ui.add(
        egui::Button::new(
            egui::RichText::new(label)
                .size(10.0)
                .strong()
                .color(text_color),
        )
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, stroke))
        .corner_radius(CornerRadius::same(5))
        .min_size(Vec2::new(22.0, 21.0)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Primary CTA button matching `Open Quick Setup` (crisp rounded Sky-Blue fill + bold obsidian text).
pub fn gradient_primary_button(ui: &mut Ui, label: &str, width: f32, height: f32) -> Response {
    ui.add_sized(
        [width, height],
        egui::Button::new(
            egui::RichText::new(label)
                .size(11.0)
                .strong()
                .color(Color32::from_rgb(9, 11, 16)),
        )
        .fill(crate::modern_ui::theme::ACCENT_PIANO)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(6)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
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
    let box_w = if label.is_empty() {
        diameter + 4.0
    } else {
        (diameter + 16.0).max(50.0)
    };
    let box_h = if label.is_empty() {
        diameter + 4.0
    } else {
        diameter + 30.0
    };
    ui.allocate_ui_with_layout(
        Vec2::new(box_w, box_h),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.y = 1.5;
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::splat(diameter), Sense::click_and_drag());
            let tip = if label.is_empty() {
                format!(
                    "Master Level: {}\nDrag vertically · Double-click to reset",
                    format_knob_value(*value, min, max, unit)
                )
            } else {
                format!(
                    "{label}: {}\nDrag vertically · Double-click to reset",
                    format_knob_value(*value, min, max, unit)
                )
            };
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text(tip);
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

            // Outer recessed track + soft glowing active arc (matches HTML Serum-style knobs)
            paint_arc(
                p,
                c,
                r_track,
                start_a,
                start_a + sweep,
                2.8,
                theme::border_subtle(),
            );
            if norm > 0.005 {
                paint_arc(p, c, r_track, start_a, cur_a, 5.2, dim_accent(accent, 42));
                paint_arc(p, c, r_track, start_a, cur_a, 2.6, accent);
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

            // 3D metallic knob body: subtle drop shadow + bevel + top rim highlight
            let light = theme::is_light_mode();
            p.circle_filled(
                c + Vec2::new(0.0, 1.5),
                r_body + 0.5,
                Color32::from_black_alpha(if light { 28 } else { 120 }),
            );
            let body_fill = if light {
                if resp.hovered() || resp.dragged() {
                    Color32::from_rgb(241, 245, 249)
                } else {
                    Color32::from_rgb(255, 255, 255)
                }
            } else if resp.hovered() || resp.dragged() {
                theme::BG_SURFACE_3
            } else {
                Color32::from_rgb(28, 35, 50)
            };
            p.circle(
                c,
                r_body,
                body_fill,
                Stroke::new(1.0_f32, theme::border_strong()),
            );
            p.circle_stroke(
                c,
                (r_body - 1.2).max(2.0),
                Stroke::new(
                    0.8_f32,
                    if light {
                        Color32::from_black_alpha(12)
                    } else {
                        Color32::from_white_alpha(18)
                    },
                ),
            );

            let dir = Vec2::new(cur_a.sin(), -cur_a.cos());
            p.line_segment(
                [c + dir * (r_body * 0.22), c + dir * (r_body * 0.88)],
                Stroke::new(2.0_f32, theme::text_primary()),
            );

            if !label.is_empty() {
                ui.label(
                    egui::RichText::new(label)
                        .size(9.5)
                        .strong()
                        .color(theme::text_secondary()),
                );
                let val_str = format_knob_value(*value, min, max, unit);
                ui.label(
                    egui::RichText::new(val_str)
                        .size(9.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            }
        },
    );
    changed
}

fn format_knob_value(value: f32, _min: f32, max: f32, unit: &str) -> String {
    if unit == "Hz" {
        if value >= 1000.0 {
            format!("{:.1}k", value / 1000.0)
        } else {
            format!("{}Hz", value.round() as i32)
        }
    } else if unit == "ms" {
        if value >= 1000.0 {
            format!("{:.1}s", value / 1000.0)
        } else {
            format!("{}ms", value.round() as i32)
        }
    } else if unit == "dB" {
        format!("{:+.0}dB", value.round())
    } else if unit == "%" {
        if max <= 1.05 {
            format!("{}%", (value * 100.0).round() as i32)
        } else {
            format!("{}%", (value / max.max(1e-6) * 100.0).round() as i32)
        }
    } else {
        format!("{}{unit}", value.round() as i32)
    }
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

/// Vertical glowing layer volume fader (`0.0..=1.0`), 20px wide to match `layer_button`.
pub fn vertical_fader(ui: &mut Ui, value: &mut f32, accent: Color32, height: f32) -> bool {
    let mut changed = false;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(20.0, height), Sense::click_and_drag());
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::ResizeVertical)
        .on_hover_text(format!(
            "Layer Level: {}%\nDrag vertically to adjust",
            (*value * 100.0).round() as u32
        ));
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
        theme::bg_inset(),
        Stroke::new(1.0_f32, theme::border_subtle()),
        egui::StrokeKind::Inside,
    );
    // Single-mesh smooth vertical gradient with rounded bottom corners (zero seam at any opacity/zoom)
    let inner = rect.shrink(2.0);
    let fill_h = (*value * inner.height()).max(0.0);
    if fill_h > 1.0 {
        let bg = theme::bg_inset();
        let blend_opaque = |a: f32| -> Color32 {
            let mix =
                |b: u8, c: u8| -> u8 { ((b as f32) * (1.0 - a) + (c as f32) * a).round() as u8 };
            Color32::from_rgb(
                mix(bg.r(), accent.r()),
                mix(bg.g(), accent.g()),
                mix(bg.b(), accent.b()),
            )
        };
        let top_c = blend_opaque(0.92);
        let bot_c = blend_opaque(0.38);
        let lerp_c = |t: f32| -> Color32 {
            let t = t.clamp(0.0, 1.0);
            let ch =
                |a: u8, b: u8| -> u8 { ((a as f32) + ((b as f32) - (a as f32)) * t).round() as u8 };
            Color32::from_rgb(
                ch(top_c.r(), bot_c.r()),
                ch(top_c.g(), bot_c.g()),
                ch(top_c.b(), bot_c.b()),
            )
        };
        let top_y = inner.bottom() - fill_h;
        let r = 3.0_f32.min(fill_h).min(inner.width() * 0.5);
        let y_curve = (inner.bottom() - r).max(top_y);

        let mut rows: Vec<(f32, f32)> = Vec::with_capacity(7);
        rows.push((top_y, 0.0));
        if y_curve > top_y + 0.01 {
            rows.push((y_curve, 0.0));
        }
        const ARC_STEPS: usize = 5;
        for k in 1..=ARC_STEPS {
            let a = (k as f32 / ARC_STEPS as f32) * (PI * 0.5);
            let y = (y_curve + r * a.sin()).min(inner.bottom());
            let inset = r * (1.0 - a.cos());
            rows.push((y, inset));
        }

        let mut mesh = egui::Mesh::default();
        for &(y, inset) in &rows {
            let t = (y - top_y) / fill_h.max(1e-4);
            let col = lerp_c(t);
            mesh.colored_vertex(Pos2::new(inner.left() + inset, y), col);
            mesh.colored_vertex(Pos2::new(inner.right() - inset, y), col);
        }
        for i in 0..(rows.len() - 1) {
            let base = (i * 2) as u32;
            mesh.add_triangle(base, base + 1, base + 3);
            mesh.add_triangle(base, base + 3, base + 2);
        }
        p.add(egui::Shape::mesh(mesh));
    }
    let cap_y = (inner.bottom() - 2.5 - *value * (inner.height() - 5.0))
        .clamp(inner.top() + 2.5, inner.bottom() - 2.5);
    let cap = Rect::from_center_size(
        Pos2::new(inner.center().x, cap_y),
        Vec2::new(inner.width() + 1.0, 6.0),
    );
    p.rect_filled(
        cap.translate(Vec2::new(0.0, 1.2)),
        CornerRadius::same(2),
        Color32::from_black_alpha(if theme::is_light_mode() { 45 } else { 110 }),
    );
    if theme::is_light_mode() {
        p.rect(
            cap,
            CornerRadius::same(2),
            Color32::WHITE,
            Stroke::new(1.0_f32, theme::border_strong()),
            egui::StrokeKind::Inside,
        );
    } else {
        p.rect_filled(cap, CornerRadius::same(2), theme::TEXT_PRIMARY);
        p.line_segment(
            [
                Pos2::new(cap.left() + 1.0, cap.top() + 1.0),
                Pos2::new(cap.right() - 1.0, cap.top() + 1.0),
            ],
            Stroke::new(1.0_f32, Color32::WHITE),
        );
    }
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
    ui.allocate_ui_with_layout(
        Vec2::new(30.0, height + 36.0),
        egui::Layout::top_down(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                egui::RichText::new(format!("{}", *value))
                    .size(10.0)
                    .monospace()
                    .strong()
                    .color(ACCENT_ORGAN),
            );
            let (rect, resp) =
                ui.allocate_exact_size(Vec2::new(20.0, height), Sense::click_and_drag());
            let resp = resp
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text(format!(
                    "Harmonic Drawbar {footage}: {}/8\nDrag vertically to adjust",
                    *value
                ));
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
                theme::bg_inset(),
                Stroke::new(1.0_f32, theme::border_subtle()),
                egui::StrokeKind::Inside,
            );
            let norm = (*value as f32) / 8.0;
            let cap_y = (rect.top() + 6.0 + norm * (rect.height() - 12.0))
                .clamp(rect.top() + 6.0, rect.bottom() - 6.0);
            let cap = Rect::from_center_size(
                Pos2::new(rect.center().x, cap_y),
                Vec2::new(rect.width() - 4.0, 8.0),
            );
            // Stop the amber bar cleanly at cap.top() so it never bleeds through the cap
            // when an inactive section uses `multiply_opacity`.
            let fill_bottom = (cap.top() + 0.5).max(rect.top() + 2.0);
            if fill_bottom > rect.top() + 2.5 {
                let fill_rect = Rect::from_min_max(
                    Pos2::new(rect.left() + 3.0, rect.top() + 2.0),
                    Pos2::new(rect.right() - 3.0, fill_bottom),
                );
                p.rect_filled(
                    fill_rect,
                    CornerRadius {
                        nw: 2,
                        ne: 2,
                        sw: 0,
                        se: 0,
                    },
                    dim_accent(ACCENT_ORGAN, 200),
                );
            }
            let cap_col = if is_white {
                Color32::WHITE
            } else {
                Color32::from_rgb(71, 85, 105)
            };
            p.rect(
                cap,
                CornerRadius::same(2),
                cap_col,
                Stroke::new(
                    0.8_f32,
                    if theme::is_light_mode() && is_white {
                        theme::border_strong()
                    } else {
                        Color32::TRANSPARENT
                    },
                ),
                egui::StrokeKind::Inside,
            );
            ui.label(
                egui::RichText::new(footage)
                    .size(9.0)
                    .monospace()
                    .color(TEXT_MUTED),
            );
        },
    );
    changed
}

/// Serum-style live Synth oscillator + LP filter response scope.
pub fn synth_scope(ui: &mut Ui, cutoff: f32, resonance: f32, shape: f32, title: &str) {
    let w = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 40.0), Sense::hover());
    let p = ui.painter();
    let light = theme::is_light_mode();
    p.rect(
        rect,
        CornerRadius::same(5),
        theme::bg_inset(),
        Stroke::new(1.0_f32, theme::border_subtle()),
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
    let scope_txt = if light {
        theme::text_secondary()
    } else {
        dim_accent(theme::TEXT_PRIMARY, 180)
    };
    let flt_stroke_col = if light {
        Color32::from_rgb(124, 58, 237)
    } else {
        Color32::from_rgb(192, 132, 252)
    };
    p.add(egui::Shape::line(
        flt_pts,
        Stroke::new(1.8_f32, flt_stroke_col),
    ));

    p.text(
        rect.left_top() + Vec2::new(6.0, 4.0),
        Align2::LEFT_TOP,
        title,
        FontId::monospace(8.5),
        scope_txt,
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
        scope_txt,
    );
}

/// FabFilter-style horizontal Gain Reduction meter for the Comp FX card.
pub fn gain_reduction_meter(ui: &mut Ui, amount: f32) {
    let gr = amount.clamp(0.0, 1.0);
    let meter_w = (ui.available_width() - 16.0).max(72.0);
    egui::Frame::NONE
        .fill(theme::bg_inset())
        .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(egui::Margin::symmetric(6, 4))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(meter_w);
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
                let (rect, _) = ui.allocate_exact_size(Vec2::new(meter_w, 7.0), Sense::hover());
                let p = ui.painter();
                let track_c = if theme::is_light_mode() {
                    Color32::from_rgb(226, 232, 240)
                } else {
                    Color32::from_rgb(20, 25, 37)
                };
                p.rect_filled(rect, CornerRadius::same(3), track_c);
                let fw = rect.width() * gr;
                let fill = Rect::from_min_max(Pos2::new(rect.right() - fw, rect.top()), rect.max);
                p.rect_filled(fill, CornerRadius::same(2), ACCENT_FX);
                // Evenly spaced dB scale labels matching HTML (-12 | -6 | -3 | 0 dB)
                let (lbl_rect, _) =
                    ui.allocate_exact_size(Vec2::new(meter_w, 11.0), Sense::hover());
                let p = ui.painter();
                for (frac, align, txt) in [
                    (0.0_f32, Align2::LEFT_CENTER, "-12"),
                    (0.35_f32, Align2::CENTER_CENTER, "-6"),
                    (0.68_f32, Align2::CENTER_CENTER, "-3"),
                    (1.0_f32, Align2::RIGHT_CENTER, "0 dB"),
                ] {
                    p.text(
                        Pos2::new(
                            lbl_rect.left() + lbl_rect.width() * frac,
                            lbl_rect.center().y,
                        ),
                        align,
                        txt,
                        FontId::monospace(8.0),
                        TEXT_MUTED,
                    );
                }
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modern_ui::theme::ACCENT_PIANO;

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
