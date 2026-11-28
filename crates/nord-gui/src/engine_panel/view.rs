//! Drawing of the engine selector: the radios, the precision selector, and the status lines. The
//! state and the readings live in `mod.rs`.

use super::{EngineKind, EnginePanel, LleAvailability, PrecisionMode};
use std::path::Path;

/// Shown under the selector. EMPIRICAL (LLE half): exact LLE ran x3.5 over the 46.08 us pass budget
/// on ORG Core2, measured by the `ns4-lle4` benchmark, D249, `docs/research/sharc-lle-realtime.md`.
/// ASSUMED (HLE half): "built to play in real time" is the PRD budget, not measured on every
/// machine; a real-time benchmark per machine would confirm it.
const EXPLAIN: &str = "The built-in engine (HLE) is the default and is built to play in real time. The low-level engine (LLE) runs your own Nord OS update file instruction by instruction: it is exact, but may not run in real time on every machine. It is opt-in and is never used unless you choose it.";

/// Plain name of an engine for the status lines.
fn name(k: EngineKind) -> &'static str {
    match k {
        EngineKind::Hle => "Built-in (HLE, default)",
        EngineKind::Lle => "Low-level (LLE)",
    }
}

impl EnginePanel {
    /// Draws the selector, the status lines and the fallback notices.
    pub fn show(&mut self, ui: &mut egui::Ui, os_update: Option<&Path>) {
        ui.strong("Engine (experimental)");
        ui.label(EXPLAIN);
        let mut pick = self.requested;
        ui.horizontal(|ui| {
            ui.label("Saved choice:");
            ui.radio_value(&mut pick, EngineKind::Hle, "Built-in (HLE)");
            ui.radio_value(&mut pick, EngineKind::Lle, "Low-level (LLE)");
        });
        if pick != self.requested {
            self.select(pick);
        }
        let mut prec = self.precision;
        let enabled = self.precision_enabled();
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal(|ui| {
                ui.label("Precision:");
                ui.radio_value(&mut prec, PrecisionMode::Exact, "Exact (bit-exact, 40-bit)");
                ui.radio_value(&mut prec, PrecisionMode::Fast, "Fast (f32, real-time)");
            });
        });
        if !enabled {
            ui.label("Precision applies only to the low-level engine (LLE); select it above.");
        }
        if enabled && prec != self.precision {
            self.select_precision(prec);
        }
        self.show_status(ui, os_update);
        ui.label("There is no live switch: a change applies the next time the app starts.");
        if let Some(m) = &self.message {
            ui.label(m);
        }
    }

    /// The read-only lines: what runs now, what would run after a restart, and why they differ.
    fn show_status(&self, ui: &mut egui::Ui, os_update: Option<&Path>) {
        let run = &self.running;
        ui.label(format!(
            "Running this session: {}",
            name(run.choice.effective)
        ));
        if let Some(src) = run.override_source {
            ui.label(format!("{src} overrides the saved choice for this run."));
        }
        let after = self.reading(os_update);
        ui.label(format!("After restart: {}", name(after.choice.effective)));
        ui.label(match &after.backend {
            LleAvailability::Available => "Low-level engine in this build: available".to_string(),
            LleAvailability::Unavailable(r) => {
                format!("Low-level engine in this build: not available ({r})")
            }
        });
        ui.label(if after.os_update_present {
            "Nord OS update file: set"
        } else {
            "Nord OS update file: not set (the low-level engine needs your own copy)"
        });
        let mut lines: Vec<&String> = Vec::new();
        for l in run
            .choice
            .notice
            .iter()
            .chain(&after.choice.notice)
            .chain(&run.notes)
            .chain(&after.notes)
        {
            if !lines.contains(&l) {
                lines.push(l);
            }
        }
        for l in lines {
            ui.label(l);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::*;
    use super::*;
    #[test]
    fn the_panel_explains_availability_and_the_fallback_reason() {
        let mut p = panel(Some(config("text")), Some(&file()), DOWN);
        p.select(EngineKind::Lle);
        let all = draw(&mut p, Some(&file()));
        for want in [
            "default",
            "may not run in real time",
            "Running this session: Built-in",
            "After restart: Built-in",
            "not available (no engine)",
            "Nord OS update file: set",
            "Using the built-in engine",
            "next time the app starts",
        ] {
            assert!(all.contains(want), "missing {want:?} in:\n{all}");
        }
        // LLE is saved but no update file is set: the prompt is the notice
        assert!(draw(&mut p, None).contains("Nord OS update file: not set"));
        assert!(p
            .after_restart(None)
            .notice
            .unwrap()
            .contains("Nord OS update file"));
    }

    #[test]
    fn the_settings_dialog_shows_the_engine_selector_on_the_os_update_tab() {
        use crate::debug_dialog::{show_debug_dialog, DebugDialogState, DebugTab};
        use crate::{audio::AudioHandle, firmware_panel::FirmwarePanelState as Fw};
        use crate::{library::BackupLibraryState, os_update_panel::OsUpdatePanel};
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = crate::panel::Stage4PanelState::default();
        let mut library = BackupLibraryState::new();
        let mut firmware = Fw::new(Default::default());
        let mut os_update = OsUpdatePanel::new(None, None);
        let mut dlg = DebugDialogState::default();
        dlg.open_tab(DebugTab::OsUpdate);
        let mut all = String::new();
        for _ in 0..2 {
            let out = ctx.run(Default::default(), |ctx| {
                show_debug_dialog(
                    ctx,
                    &mut dlg,
                    &mut state,
                    &mut library,
                    &mut firmware,
                    &mut os_update,
                    &audio,
                );
            });
            all.push_str(&texts(&out));
        }
        assert!(all.contains("Engine (experimental)"), "dialog text:\n{all}");
        assert!(all.contains("Saved choice:"));
    }
}
