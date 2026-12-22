//! The vendored repaint filter (D443) against real editor frames: an idle editor must stop
//! painting, and anything that changes the picture must paint at once.

use super::dialog_tests::{editor, frame};
use egui_baseview::repaint_filter::{RepaintFilter, Surface, HEARTBEAT};
use nih_plug_egui::egui;
use std::time::{Duration, Instant};

const SURFACE: Surface = Surface {
    width: 1280,
    height: 820,
    pixels_per_point: 1.0,
    clear_color: [0.0, 0.0, 0.0, 1.0],
};

#[test]
fn an_idle_editor_paints_only_on_the_heartbeat_and_a_change_paints_at_once() {
    let (mut st, _rx) = editor();
    let ctx = egui::Context::default();
    for _ in 0..16 {
        let _ = frame(&ctx, &mut st);
    }
    let mut filter = RepaintFilter::default();
    let start = Instant::now();
    let tick = Duration::from_millis(15);
    let mut paints = 0;
    let mut last = Vec::new();
    for i in 0..64u32 {
        last = frame(&ctx, &mut st).shapes;
        paints += u32::from(filter.needs_paint(start + tick * i, SURFACE, &last, false));
    }
    // 64 ticks of 15 ms: the first paint and one per elapsed heartbeat.
    let beats = (tick * 63).as_millis() / HEARTBEAT.as_millis();
    assert!(paints >= 2 && u128::from(paints) <= beats + 1, "{paints}");

    // Each thing that changes the pixels paints on the very next tick.
    let now = start + tick * 63;
    assert!(filter.needs_paint(now, SURFACE, &last, true), "textures");
    let resized = Surface {
        width: 1000,
        ..SURFACE
    };
    assert!(filter.needs_paint(now, resized, &last, false), "surface");
    st.modern.settings_open = true;
    let _ = frame(&ctx, &mut st);
    let drawer = frame(&ctx, &mut st).shapes;
    assert!(filter.needs_paint(now, resized, &drawer, false), "shapes");
    assert!(!filter.needs_paint(now, resized, &drawer, false));
}
