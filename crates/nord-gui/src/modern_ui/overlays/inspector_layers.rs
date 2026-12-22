//! The per-layer sound rows of the preset browser's INSPECTOR (issue #1047): Organ A / B,
//! Piano A / B and Synth A / B / C.

use crate::audio::AudioHandle;
use crate::modern_ui::state::ModernUiState;
use crate::modern_ui::zones::Section;
use crate::panel::Stage4PanelState;
use crate::telemetry::PanelTelemetry;
use nord_core::synth::SynthOscMode;

/// One layer's line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct LayerRow {
    pub section: Section,
    pub key: &'static str,
    /// Organ model, piano name, or synth sample name / oscillator mode.
    pub sound: String,
    pub on: bool,
}

impl LayerRow {
    /// The row's label. It carries the off marker, so a long sound name cannot cut it away.
    pub fn label(&self) -> String {
        if self.on {
            self.key.to_owned()
        } else {
            format!("{} (off)", self.key)
        }
    }
}

/// The seven layers in the engine's `LayerId` order.
pub(super) fn rows(
    state: &Stage4PanelState,
    modern: &ModernUiState,
    audio: &AudioHandle,
) -> [LayerRow; 7] {
    let row = |section, key, sound: String, on| LayerRow {
        section,
        key,
        sound,
        on,
    };
    let organ = |key, model, on| row(Section::Organ, key, format!("{model:?}"), on);
    let piano = |layer, key, on| {
        let sound = state.piano_name(layer).unwrap_or("No Piano Loaded");
        row(Section::Piano, key, sound.to_owned(), on)
    };
    let synth = |layer, key, mode, on| {
        let sound = match mode {
            SynthOscMode::Sample => state
                .sample_name(layer)
                .unwrap_or("No Sample Loaded")
                .to_owned(),
            other => format!("{other:?}"),
        };
        row(Section::Synth, key, sound, on)
    };
    let [b, c] = &modern.synth_view;
    [
        organ("Organ A", state.organ_model, state.organ_a_active),
        organ("Organ B", modern.organ_view_b.model, state.organ_b_active),
        piano(0, "Piano A", state.piano_a_active),
        piano(1, "Piano B", state.piano_b_active),
        synth(0, "Synth A", state.synth_osc_mode, state.synth_a_active),
        synth(1, "Synth B", b.osc_mode, state.synth_b_active),
        synth(2, "Synth C", c.osc_mode, state.synth_c_active),
    ]
    .map(with_engine_activity(audio.telemetry().latest()))
}

/// The engine's mask follows the selected Layer Scene; the panel flags hold scene I, so they are
/// only the fallback while the engine is not running.
fn with_engine_activity(telemetry: PanelTelemetry) -> impl FnMut(LayerRow) -> LayerRow {
    let mut layer = 0;
    move |mut row| {
        if let Some(t) = telemetry.get() {
            row.on = t.layer_active(layer);
        }
        layer += 1;
        row
    }
}

/// The inspector column: seven layer rows do not fit a short window, so it scrolls within `height`.
pub fn scrolling_column(
    ui: &mut egui::Ui,
    height: f32,
    add: impl FnOnce(&mut egui::Ui),
) -> egui::scroll_area::ScrollAreaOutput<()> {
    egui::ScrollArea::vertical()
        .id_salt("ndm1_browser_inspector")
        .max_height(height)
        .show(ui, add)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::organ::OrganModel;

    #[test]
    fn every_layer_shows_its_own_sound_and_off_layers_are_marked() {
        let mut state = Stage4PanelState {
            loaded_piano_name: Some("Grand".into()),
            loaded_piano_b_name: Some("Rhodes".into()),
            loaded_sample_bc_names: [None, Some("Strings".into())],
            piano_a_active: true,
            piano_b_active: false,
            synth_c_active: true,
            ..Stage4PanelState::default()
        };
        state.organ_model = OrganModel::B3;
        let mut modern = ModernUiState::new(true);
        modern.organ_view_b.model = OrganModel::Vox;
        modern.synth_view[0].osc_mode = SynthOscMode::Fm;
        modern.synth_view[1].osc_mode = SynthOscMode::Sample;
        let (audio, _rx) = AudioHandle::new();
        let r = rows(&state, &modern, &audio);
        assert_eq!(r[0].sound, "B3");
        assert_eq!(r[1].sound, "Vox");
        assert_eq!(
            (r[2].label().as_str(), r[2].sound.as_str()),
            ("Piano A", "Grand")
        );
        assert_eq!(
            (r[3].label().as_str(), r[3].sound.as_str()),
            ("Piano B (off)", "Rhodes")
        );
        assert_eq!(r[4].sound, "Analog");
        assert_eq!(r[5].sound, "Fm");
        assert_eq!(r[6].sound, "Strings");
    }

    #[test]
    fn a_tall_inspector_scrolls_inside_its_height() {
        let ctx = egui::Context::default();
        let mut sizes = None;
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let out = scrolling_column(ui, 100.0, |ui| {
                    for n in 0..30 {
                        ui.label(format!("row {n}"));
                    }
                });
                sizes = Some((out.inner_rect.height(), out.content_size.y));
            });
        });
        let (view, content) = sizes.unwrap();
        assert!(view <= 100.0 && content > view, "{view} {content}");
    }

    #[test]
    fn off_markers_follow_the_engine_scene_when_it_runs() {
        let state = Stage4PanelState {
            piano_a_active: true,
            ..Stage4PanelState::default()
        };
        let modern = ModernUiState::new(true);
        let (audio, _rx) = AudioHandle::new();
        assert!(
            rows(&state, &modern, &audio)[2].on,
            "no engine: panel flags"
        );

        let mut engine = nord_core::engine::Stage4Engine::new(48_000.0);
        engine.attach_telemetry(audio.telemetry().cell());
        engine.publish_telemetry();
        let mask = audio.telemetry().latest();
        let mask = mask.get().expect("published");
        for (layer, row) in rows(&state, &modern, &audio).iter().enumerate() {
            assert_eq!(row.on, mask.layer_active(layer), "{}", row.key);
        }
    }
}
