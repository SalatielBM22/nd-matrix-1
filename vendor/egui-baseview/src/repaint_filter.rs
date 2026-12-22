//! Skips painting a frame that is identical to the one already on screen (nd matrix 1, D443).
//!
//! `nih_plug_egui` asks for a repaint on every frame tick (15 ms on Windows), so without this the
//! editor tessellated, drew and swapped (with vsync, on the host's UI thread) about 64 times a
//! second while nothing moved.

use std::time::{Duration, Instant};

use egui::epaint::ClippedShape;

/// Longest time an unchanged window goes without a paint, so that pixels the system dropped come
/// back (a window mapped late, uncovered without an event).
/// ASSUMED: 250 ms is short enough to pass as a slow first paint and 16 times fewer paints than the
/// frame timer. Confirm by opening and covering the editor in hosts on Windows and macOS.
pub const HEARTBEAT: Duration = Duration::from_millis(250);

/// What, besides the shapes, decides the pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surface {
    pub width: u32,
    pub height: u32,
    pub pixels_per_point: f32,
    pub clear_color: [f32; 4],
}

/// Remembers the last painted frame.
#[derive(Default)]
pub struct RepaintFilter {
    shapes: Vec<ClippedShape>,
    surface: Option<Surface>,
    painted_at: Option<Instant>,
}

impl RepaintFilter {
    /// Whether this frame has to be painted. A `true` answer records it as the painted frame.
    pub fn needs_paint(
        &mut self,
        now: Instant,
        surface: Surface,
        shapes: &[ClippedShape],
        textures_changed: bool,
    ) -> bool {
        let fresh = self
            .painted_at
            .is_some_and(|at| now.saturating_duration_since(at) < HEARTBEAT);
        if fresh && !textures_changed && self.surface == Some(surface) && self.shapes == shapes {
            return false;
        }
        self.shapes.clear();
        self.shapes.extend_from_slice(shapes);
        self.surface = Some(surface);
        self.painted_at = Some(now);
        true
    }
}
