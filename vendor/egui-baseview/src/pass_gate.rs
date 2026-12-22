//! Skips the whole egui pass while nothing can have changed (nd matrix 1, D463).
//!
//! Opt-in: an application that stores a [`ChangeProbe`] in the context tells the window which
//! state besides input it draws. Without one every frame tick runs a pass, as before.

use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::repaint_filter::HEARTBEAT;

/// Asked once per frame tick; `true` when something the UI draws changed since the last call.
#[derive(Clone)]
pub struct ChangeProbe(Arc<dyn Fn() -> bool + Send + Sync>);

impl ChangeProbe {
    pub fn new(changed: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        Self(Arc::new(changed))
    }

    pub fn changed(&self) -> bool {
        (self.0)()
    }

    /// Store the probe in `ctx`, where the window looks for it.
    pub fn install(self, ctx: &egui::Context) {
        ctx.data_mut(|d| d.insert_temp(Self::id(), self));
    }

    pub fn of(ctx: &egui::Context) -> Option<Self> {
        ctx.data(|d| d.get_temp(Self::id()))
    }

    fn id() -> egui::Id {
        egui::Id::new("egui_baseview_change_probe")
    }
}

/// When the next pass is due.
#[derive(Debug, Default)]
pub struct PassGate {
    passed_at: Option<Instant>,
    /// Delay the last pass asked for, as a point in time.
    due: Option<Instant>,
    surface: Option<(egui::Rect, bool)>,
}

impl PassGate {
    /// Whether this tick has to run a pass for `input`, given what the probe said.
    pub fn needs_pass(&mut self, now: Instant, input: &egui::RawInput, changed: bool) -> bool {
        let surface = input.screen_rect.map(|r| (r, input.focused));
        let resized = self.surface != surface;
        self.surface = surface;
        changed
            || resized
            || !input.events.is_empty()
            || !input.dropped_files.is_empty()
            || !input.hovered_files.is_empty()
            || self.due.is_some_and(|due| now >= due)
            // The same heartbeat as the paint filter, so a heartbeat pass is also painted and
            // pixels the system dropped come back.
            || self
                .passed_at
                .is_none_or(|at| now.saturating_duration_since(at) >= HEARTBEAT)
    }

    /// Record a pass that ran at `now` and asked for the next one after `repaint_delay`.
    pub fn passed(&mut self, now: Instant, repaint_delay: Duration) {
        self.passed_at = Some(now);
        self.due = now.checked_add(repaint_delay);
    }
}
