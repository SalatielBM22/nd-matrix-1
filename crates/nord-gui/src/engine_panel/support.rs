//! Shared fixtures of the engine panel tests: probes, temp config paths, a panel without process
//! state, and drawing the panel headless to read its text.

use super::EnginePanel;
use nord_core::engine_select::LleAvailability;
use std::path::{Path, PathBuf};

/// A probe that reports the LLE engine as available.
pub const UP: fn() -> LleAvailability = || LleAvailability::Available;
/// A probe that reports it as unavailable, with a fixed reason.
pub const DOWN: fn() -> LleAvailability = || LleAvailability::Unavailable("no engine".into());

/// A config path unique to `name` and the test process.
pub fn config(name: &str) -> PathBuf {
    std::env::temp_dir()
        .join(format!("ns4-gui-engine-{name}-{}", std::process::id()))
        .join("config.json")
}

/// An update file that exists (any existing path does for the selector).
pub fn file() -> PathBuf {
    std::env::temp_dir()
}

/// A panel for a run with no flag and no `NS4_ENGINE`, whatever the test process has.
pub fn panel(
    config: Option<PathBuf>,
    os: Option<&Path>,
    probe: fn() -> LleAvailability,
) -> EnginePanel {
    EnginePanel::new_with(config, &[], None, os, probe)
}

/// All text drawn in one frame.
pub fn texts(out: &egui::FullOutput) -> String {
    out.shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::epaint::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Draws `p` once without a display and returns its text.
pub fn draw(p: &mut EnginePanel, os: Option<&Path>) -> String {
    let ctx = egui::Context::default();
    texts(&ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| p.show(ui, os));
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixtures_build_a_panel_and_read_its_text() {
        assert_ne!(config("a"), config("b"));
        assert!(file().exists());
        let mut p = panel(None, None, DOWN);
        assert!(draw(&mut p, None).contains("Engine (experimental)"));
        assert_eq!(UP(), LleAvailability::Available);
    }
}
