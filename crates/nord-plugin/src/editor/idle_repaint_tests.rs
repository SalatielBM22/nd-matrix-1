//! The vendored repaint filter (D443) and pass gate (D463) against real editor frames: an idle
//! editor must stop painting and laying out, and anything that changes the picture must do both
//! at once.

use super::dialog_tests::{editor, frame};
use super::draw::{draw_editor, DEFAULT_SIZE};
use super::idle_probe::probe;
use super::sink::test_support::Recorder;
use egui_baseview::pass_gate::{ChangeProbe, PassGate};
use egui_baseview::repaint_filter::{RepaintFilter, Surface, HEARTBEAT};
use nih_plug_egui::egui;
use nih_plug_egui::EguiState;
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

const TICK: Duration = Duration::from_millis(15);

fn input() -> egui::RawInput {
    let size = egui::vec2(DEFAULT_SIZE.0 as f32, DEFAULT_SIZE.1 as f32);
    egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
        ..Default::default()
    }
}

/// `ticks` frame ticks as the window runs them; returns how many ran a pass.
fn run_ticks(
    ctx: &egui::Context,
    st: &mut super::draw::EditorState,
    gate: &mut PassGate,
    start: Instant,
    ticks: std::ops::Range<u32>,
) -> u32 {
    let egui_state = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
    let mut passes = 0;
    for i in ticks {
        let now = start + TICK * i;
        let changed = ChangeProbe::of(ctx).expect("installed").changed();
        if gate.needs_pass(now, &input(), changed) {
            let out = ctx.run(input(), |ctx| {
                draw_editor(ctx, &egui_state, st, Recorder::default())
            });
            gate.passed(
                now,
                out.viewport_output[&egui::ViewportId::ROOT].repaint_delay,
            );
            passes += 1;
        }
    }
    passes
}

#[test]
fn an_idle_editor_lays_out_only_on_the_heartbeat() {
    let (mut st, _rx) = editor();
    let ctx = egui::Context::default();
    probe(&st).install(&ctx);
    let mut gate = PassGate::default();
    let start = Instant::now();
    run_ticks(&ctx, &mut st, &mut gate, start, 0..64);
    // Settled: 640 ticks are 9.6 s, so about one pass per 250 ms and never one per tick.
    let passes = run_ticks(&ctx, &mut st, &mut gate, start, 64..704);
    assert!((30..=40).contains(&passes), "{passes}");
}

#[test]
fn input_a_resize_a_requested_delay_and_the_first_tick_run_a_pass() {
    let mut gate = PassGate::default();
    let t = Instant::now();
    assert!(gate.needs_pass(t, &input(), false), "first tick");
    gate.passed(t, Duration::MAX);
    assert!(!gate.needs_pass(t + TICK, &input(), false), "idle");
    assert!(gate.needs_pass(t + TICK, &input(), true), "probe");

    let mut moved = input();
    moved
        .events
        .push(egui::Event::PointerMoved(egui::pos2(1.0, 1.0)));
    assert!(gate.needs_pass(t + TICK, &moved, false), "pointer");
    let mut dropped = input();
    dropped.dropped_files.push(Default::default());
    assert!(gate.needs_pass(t + TICK, &dropped, false), "drop");
    let mut resized = input();
    resized.screen_rect = Some(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(900.0, 600.0),
    ));
    assert!(gate.needs_pass(t + TICK, &resized, false), "resize");
    assert!(!gate.needs_pass(t + TICK, &resized, false));

    gate.passed(t, Duration::from_millis(100));
    assert!(!gate.needs_pass(t + Duration::from_millis(99), &resized, false));
    assert!(gate.needs_pass(t + Duration::from_millis(100), &resized, false));
    gate.passed(t, Duration::MAX);
    assert!(gate.needs_pass(t + HEARTBEAT, &resized, false), "heartbeat");
}

/// An unconditional `request_repaint` in the window glue would make every tick due again, which
/// no test on the gate alone notices.
#[test]
fn the_vendored_editor_requests_a_repaint_only_without_a_probe() {
    let src = include_str!("../../../../vendor/nih_plug_egui/src/editor.rs");
    assert_eq!(src.matches("egui_ctx.request_repaint();").count(), 1);
    assert!(src.contains("ChangeProbe::of(egui_ctx).is_none()"));
}
