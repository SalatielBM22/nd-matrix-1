//! Modern dark pro-VST color tokens, egui visual styling, and procedural M1 icon.

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};
use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT_MODE_ACTIVE: AtomicBool = AtomicBool::new(false);

pub fn is_light_mode() -> bool {
    LIGHT_MODE_ACTIVE.load(Ordering::Relaxed)
}

pub fn bg_chassis() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(233, 238, 245)
    } else {
        BG_CHASSIS
    }
}

pub fn bg_surface() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(255, 255, 255)
    } else {
        BG_SURFACE
    }
}

pub fn bg_surface_2() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(241, 245, 249)
    } else {
        BG_SURFACE_2
    }
}

pub fn bg_inset() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(248, 250, 252)
    } else {
        BG_INSET
    }
}

pub fn border_subtle() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(203, 213, 225)
    } else {
        BORDER_SUBTLE
    }
}

pub fn border_strong() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(148, 163, 184)
    } else {
        BORDER_STRONG
    }
}

pub fn bg_surface_3() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(226, 232, 240)
    } else {
        BG_SURFACE_3
    }
}

pub fn text_primary() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(15, 23, 42)
    } else {
        TEXT_PRIMARY
    }
}

pub fn bg_header() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(248, 250, 252)
    } else {
        Color32::from_rgb(19, 23, 34)
    }
}

pub fn bg_sidebar() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(241, 245, 249)
    } else {
        Color32::from_rgb(12, 15, 24)
    }
}

pub fn text_secondary() -> Color32 {
    if is_light_mode() {
        Color32::from_rgb(71, 85, 105)
    } else {
        TEXT_SECONDARY
    }
}

pub const BG_APP: Color32 = Color32::from_rgb(9, 11, 16);
pub const BG_CHASSIS: Color32 = Color32::from_rgb(16, 19, 26);
pub const BG_SURFACE: Color32 = Color32::from_rgb(22, 26, 36);
pub const BG_SURFACE_2: Color32 = Color32::from_rgb(28, 34, 48);
pub const BG_SURFACE_3: Color32 = Color32::from_rgb(37, 45, 63);
pub const BG_INSET: Color32 = Color32::from_rgb(11, 14, 20);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(35, 42, 58);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(50, 60, 82);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(237, 242, 247);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);

pub const ACCENT_ORGAN: Color32 = Color32::from_rgb(245, 158, 11);
pub const ACCENT_PIANO: Color32 = Color32::from_rgb(56, 189, 248);
pub const ACCENT_SYNTH: Color32 = Color32::from_rgb(168, 85, 247);
pub const ACCENT_FX: Color32 = Color32::from_rgb(16, 185, 129);
pub const ACCENT_MORPH: Color32 = Color32::from_rgb(34, 211, 238);
pub const ACCENT_WARN: Color32 = Color32::from_rgb(251, 113, 133);
pub const ACCENT_GOLD: Color32 = Color32::from_rgb(251, 191, 36);

/// Returns a semi-transparent dim tint of an accent color for active pills/buttons.
pub fn dim_accent(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Applies the obsidian/graphite ND Matrix 1 dark pro-VST visuals to an egui context.
pub fn apply_modern_visuals(ctx: &egui::Context) {
    apply_modern_visuals_mode(ctx, false);
}

/// Applies either the Dark Obsidian (`light_mode = false`) or Studio Light (`light_mode = true`)
/// pro-VST theme to an egui context.
pub fn apply_modern_visuals_mode(ctx: &egui::Context, light_mode: bool) {
    LIGHT_MODE_ACTIVE.store(light_mode, Ordering::Relaxed);
    let mut style = Style::default();
    let mut visuals = if light_mode {
        Visuals::light()
    } else {
        Visuals::dark()
    };

    let chassis = bg_chassis();
    let surface = bg_surface();
    let surface2 = bg_surface_2();
    let surface3 = if light_mode {
        Color32::from_rgb(226, 232, 240)
    } else {
        BG_SURFACE_3
    };
    let inset = bg_inset();
    let b_sub = border_subtle();
    let b_str = border_strong();
    let t_pri = text_primary();
    let t_sec = if light_mode {
        Color32::from_rgb(71, 85, 105)
    } else {
        TEXT_SECONDARY
    };

    visuals.dark_mode = !light_mode;
    visuals.override_text_color = Some(t_pri);
    visuals.panel_fill = chassis;
    visuals.window_fill = if light_mode {
        Color32::from_rgb(255, 255, 255)
    } else {
        Color32::from_rgb(15, 19, 29)
    };
    visuals.extreme_bg_color = inset;
    visuals.faint_bg_color = surface;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, b_str);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 10],
        blur: 28,
        spread: 0,
        color: Color32::from_black_alpha(if light_mode { 45 } else { 200 }),
    };

    visuals.selection.bg_fill = dim_accent(ACCENT_PIANO, 58);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PIANO);

    visuals.widgets.noninteractive.bg_fill = surface;
    visuals.widgets.noninteractive.weak_bg_fill = inset;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, b_sub);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t_sec);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    visuals.widgets.inactive.bg_fill = surface2;
    visuals.widgets.inactive.weak_bg_fill = surface2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, b_sub);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, t_pri);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);

    visuals.widgets.hovered.bg_fill = surface3;
    visuals.widgets.hovered.weak_bg_fill = surface3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, b_str);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, t_pri);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);

    visuals.widgets.active.bg_fill = dim_accent(ACCENT_PIANO, 56);
    visuals.widgets.active.weak_bg_fill = dim_accent(ACCENT_PIANO, 56);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PIANO);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, t_pri);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    visuals.widgets.open.bg_fill = surface2;
    visuals.widgets.open.weak_bg_fill = surface2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT_PIANO);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, t_pri);
    visuals.widgets.open.corner_radius = CornerRadius::same(5);

    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    style.visuals = visuals;
    style.interaction.selectable_labels = false;
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(11.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(13.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Monospace, egui::FontId::monospace(12.0));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(16.5));
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 4.0);
    style.spacing.combo_width = 132.0;
    ctx.set_style(style);
}

/// Generates a crisp `size x size` RGBA ND Matrix 1 gradient rounded-square background
/// (sky -> violet -> amber diagonal gradient, 4x4 supersampled rounded corners).
pub fn m1_gradient_rgba(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let s = size as f32;
    let scale = s / 64.0;
    let radius = 15.0_f32 * scale;
    let margin = 1.5_f32 * scale;
    let inner = s - 2.0 * margin;

    for y in 0..size {
        for x in 0..size {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let cx = (fx - s * 0.5).abs() - (inner * 0.5 - radius);
            let cy = (fy - s * 0.5).abs() - (inner * 0.5 - radius);
            let dist = (cx.max(0.0).hypot(cy.max(0.0))) + cx.max(cy).min(0.0) - radius;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let t = ((fx + fy) / (2.0 * s)).clamp(0.0, 1.0);
            let (r, g, b) = if t < 0.55 {
                let u = t / 0.55;
                (
                    lerp(56.0, 168.0, u),
                    lerp(189.0, 85.0, u),
                    lerp(248.0, 247.0, u),
                )
            } else {
                let u = (t - 0.55) / 0.45;
                (
                    lerp(168.0, 245.0, u),
                    lerp(85.0, 158.0, u),
                    lerp(247.0, 11.0, u),
                )
            };
            let idx = (y * size + x) * 4;
            rgba[idx] = r.round() as u8;
            rgba[idx + 1] = g.round() as u8;
            rgba[idx + 2] = b.round() as u8;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }
    rgba
}

/// Generates a crisp `size x size` RGBA ND Matrix 1 emblem (sky -> violet -> amber diagonal
/// gradient rounded square with 4x4 supersampled anti-aliased obsidian black "M1" emblem),
/// used for the OS window/taskbar icon.
pub fn m1_badge_rgba(size: usize) -> Vec<u8> {
    let mut rgba = m1_gradient_rgba(size);
    let s = size as f32;
    let scale = s / 64.0;
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            if rgba[idx + 3] == 0 {
                continue;
            }
            // 4x4 supersampling for silky smooth anti-aliased glyph edges
            let mut hits = 0.0_f32;
            for sy in 0..4 {
                for sx in 0..4 {
                    let gx = (x as f32 + (sx as f32 + 0.5) * 0.25) / scale;
                    let gy = (y as f32 + (sy as f32 + 0.5) * 0.25) / scale;
                    if is_m1_glyph_pixel_f(gx, gy) {
                        hits += 1.0;
                    }
                }
            }
            let cov = hits / 16.0;
            if cov > 0.0 {
                rgba[idx] = lerp(rgba[idx] as f32, 9.0, cov).round() as u8;
                rgba[idx + 1] = lerp(rgba[idx + 1] as f32, 11.0, cov).round() as u8;
                rgba[idx + 2] = lerp(rgba[idx + 2] as f32, 16.0, cov).round() as u8;
            }
        }
    }
    rgba
}

/// Generates a crisp 64x64 RGBA ND Matrix 1 window icon (sky -> violet -> amber rounded square
/// with obsidian black "M1" emblem).
pub fn m1_window_icon() -> egui::IconData {
    const SIZE: usize = 64;
    egui::IconData {
        rgba: m1_badge_rgba(SIZE),
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Clean HTML-proportioned geometric "M1" strokes in normalized 64x64 coordinates
/// (centered with generous gradient margin matching CSS `.brand-mark` font-size 10px/24px).
fn is_m1_glyph_pixel_f(xf: f32, yf: f32) -> bool {
    if !(21.5..=42.5).contains(&yf) {
        return false;
    }
    // Clean "M" (x: 15.0..38.0, stroke width ~4.2)
    let m_left = (15.0..=19.2).contains(&xf);
    let m_right = (33.8..=38.0).contains(&xf);
    let diag_l = (17.5..=27.2).contains(&xf)
        && yf <= 39.0
        && (yf - (21.5 + (xf - 17.2) * 1.78)).abs() <= 2.25;
    let diag_r = (25.8..=35.5).contains(&xf)
        && yf <= 39.0
        && (yf - (21.5 + (35.8 - xf) * 1.78)).abs() <= 2.25;
    // Clean "1" (x: 42.5..49.0) with angled top flag
    let one_stem = (44.5..=48.8).contains(&xf);
    let one_flag = (41.0..=45.5).contains(&xf)
        && (21.5..=27.5).contains(&yf)
        && (yf - (26.0 - (xf - 41.0) * 0.72)).abs() <= 1.9;
    m_left || m_right || diag_l || diag_r || one_stem || one_flag
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_is_64x64_with_black_m1_glyph_and_transparent_corners() {
        let icon = m1_window_icon();
        assert_eq!(icon.width, 64);
        assert_eq!(icon.height, 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        // Corner (0, 0) is transparent outside rounded rect.
        assert_eq!(icon.rgba[3], 0);
        // A pixel on the "M" left stem (x=17, y=32) is obsidian black (9, 11, 16, 255).
        let idx = (32 * 64 + 17) * 4;
        assert_eq!(&icon.rgba[idx..idx + 4], &[9, 11, 16, 255]);
    }

    #[test]
    fn dim_accent_preserves_rgb_and_sets_alpha() {
        let c = dim_accent(ACCENT_SYNTH, 40);
        assert_eq!(c.a(), 40);
        assert!(c.r() <= ACCENT_SYNTH.r() && c.b() >= c.r());
    }

    #[test]
    fn apply_modern_visuals_sets_dark_obsidian_panel() {
        let ctx = egui::Context::default();
        apply_modern_visuals(&ctx);
        let style = ctx.style();
        assert!(style.visuals.dark_mode);
        assert_eq!(style.visuals.panel_fill, BG_CHASSIS);
        assert_eq!(style.visuals.extreme_bg_color, BG_INSET);
    }
}
