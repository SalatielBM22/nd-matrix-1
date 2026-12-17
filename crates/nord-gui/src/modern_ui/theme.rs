//! Modern dark pro-VST color tokens, egui visual styling, and procedural M1 icon.

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};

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
    let mut style = Style::default();
    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_CHASSIS;
    visuals.window_fill = Color32::from_rgb(18, 22, 33);
    visuals.extreme_bg_color = BG_INSET;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.window_corner_radius = CornerRadius::same(10);
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.menu_corner_radius = CornerRadius::same(7);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(180),
    };

    visuals.selection.bg_fill = dim_accent(ACCENT_PIANO, 46);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_PIANO);

    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = BG_INSET;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(5);

    visuals.widgets.inactive.bg_fill = BG_SURFACE_2;
    visuals.widgets.inactive.weak_bg_fill = BG_SURFACE_2;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(5);

    visuals.widgets.hovered.bg_fill = BG_SURFACE_3;
    visuals.widgets.hovered.weak_bg_fill = BG_SURFACE_3;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(5);

    visuals.widgets.active.bg_fill = dim_accent(ACCENT_PIANO, 56);
    visuals.widgets.active.weak_bg_fill = dim_accent(ACCENT_PIANO, 56);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_PIANO);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.corner_radius = CornerRadius::same(5);

    visuals.widgets.open.bg_fill = BG_SURFACE_2;
    visuals.widgets.open.weak_bg_fill = BG_SURFACE_2;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT_PIANO);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.corner_radius = CornerRadius::same(5);

    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(7.0, 3.0);
    style.spacing.combo_width = 140.0;
    ctx.set_style(style);
}

/// Generates a crisp 64x64 RGBA ND Matrix 1 window icon (sky -> violet -> amber rounded square
/// with obsidian black "M1" emblem).
pub fn m1_window_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    let radius = 15.0_f32;
    let margin = 3.0_f32;
    let inner = SIZE as f32 - 2.0 * margin;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            // Signed distance to rounded rect
            let cx = (fx - SIZE as f32 * 0.5).abs() - (inner * 0.5 - radius);
            let cy = (fy - SIZE as f32 * 0.5).abs() - (inner * 0.5 - radius);
            let dist = (cx.max(0.0).hypot(cy.max(0.0))) + cx.max(cy).min(0.0) - radius;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let t = ((fx + fy) / (2.0 * SIZE as f32)).clamp(0.0, 1.0);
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

            let is_glyph = is_m1_glyph_pixel(x, y);
            let (pr, pg, pb) = if is_glyph {
                (9u8, 11u8, 16u8)
            } else {
                (r as u8, g as u8, b as u8)
            };
            let idx = (y * SIZE + x) * 4;
            rgba[idx] = pr;
            rgba[idx + 1] = pg;
            rgba[idx + 2] = pb;
            rgba[idx + 3] = (alpha * 255.0).round() as u8;
        }
    }

    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Crisp geometric "M1" strokes inside the 64x64 icon.
fn is_m1_glyph_pixel(x: usize, y: usize) -> bool {
    if !(19..=45).contains(&y) {
        return false;
    }
    let yf = y as f32;
    let xf = x as f32;
    // "M": left stem (14..19), right stem (34..39), two diagonals meeting at (26.5, 34)
    let m_left = (14..=18).contains(&x);
    let m_right = (34..=38).contains(&x);
    let diag_l = (18..=27).contains(&x) && (yf - (19.0 + (xf - 16.0) * 1.45)).abs() <= 2.3;
    let diag_r = (26..=35).contains(&x) && (yf - (19.0 + (36.5 - xf) * 1.45)).abs() <= 2.3;
    // "1": stem (45..50), top serif (41..46, y 21..25)
    let one_stem = (45..=49).contains(&x);
    let one_serif = (41..=45).contains(&x) && (21..=25).contains(&y);
    m_left || m_right || diag_l || diag_r || one_stem || one_serif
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
        // A pixel on the "M" left stem (x=16, y=32) is obsidian black (9, 11, 16, 255).
        let idx = (32 * 64 + 16) * 4;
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
