//! What the editor draws that changes without input (D463): host parameters (automation,
//! presets), the engine telemetry and whether the output level shows on the meter. The window
//! asks once per frame tick and skips the egui pass when nothing changed.

use super::draw::EditorState;
use super::index::ParamIndex;
use egui_baseview::pass_gate::ChangeProbe;
use nord_core::engine::TelemetryCell;
use nord_gui::audio::AudioMeter;
use std::collections::hash_map::DefaultHasher;
use std::hash::Hasher;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// Output level below which the top bar meter shows nothing.
///
/// ASSUMED: the same 0.002 the meter in `nord_gui::modern_ui` draws as silence.
const AUDIBLE_PEAK: f32 = 0.002;

struct Sources {
    index: Arc<ParamIndex>,
    telemetry: Arc<TelemetryCell>,
    meter: Arc<AudioMeter>,
}

impl Sources {
    fn fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.index.hash_values(&mut h);
        if let Some(mut t) = self.telemetry.read() {
            // The clock step advances on an idle engine and the editor does not draw it.
            t.arp_step = 0;
            for w in t.to_words() {
                h.write_u32(w);
            }
        }
        // While audible the meter animates itself; only the edges need a pass from here.
        h.write_u8(u8::from(self.meter.live_peak() > AUDIBLE_PEAK));
        h.finish()
    }
}

/// The probe of `st`'s editor.
pub(super) fn probe(st: &EditorState) -> ChangeProbe {
    let sources = Sources {
        index: st.index.clone(),
        telemetry: st.handle.telemetry.cell(),
        meter: st.handle.meter().clone(),
    };
    let last = AtomicU64::new(sources.fingerprint());
    ChangeProbe::new(move || {
        let now = sources.fingerprint();
        last.swap(now, Ordering::Relaxed) != now
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nih_plug::prelude::{FloatParam, FloatRange};

    #[test]
    fn the_probe_sees_host_parameters_telemetry_and_the_meter_edges() {
        let mut params = std::sync::Arc::new(crate::params::Stage4Params::default());
        let index = std::sync::Arc::new(crate::editor::index::ParamIndex::new(params.as_ref()));
        let (tx, _notes) = crate::editor::notes::note_queue(8);
        let (load_tx, _loads) = crate::loader::load_queue(8);
        let cell: std::sync::Arc<nord_core::engine::TelemetryCell> = Default::default();
        let mut st = EditorState::with_library(index, tx, load_tx, cell.clone(), None);
        let meter: std::sync::Arc<nord_gui::audio::AudioMeter> = Default::default();
        st.handle.set_meter(meter.clone());
        let probe = probe(&st);
        assert!(!probe.changed(), "idle");

        // What a host write does: the stored value changes under the same address (`set_plain_value`
        // is crate-private in nih-plug, see `level_rearm_tests::host_set`).
        std::sync::Arc::get_mut(&mut params)
            .expect("the index borrows by pointer only")
            .master_level = FloatParam::new("l", 0.125, FloatRange::Linear { min: 0.0, max: 1.0 });
        assert!(probe.changed(), "automation");
        assert!(!probe.changed());

        let mut engine = nord_core::engine::Stage4Engine::new(48_000.0);
        engine.attach_telemetry(cell);
        engine.publish_telemetry();
        assert!(probe.changed(), "first snapshot");
        engine.publish_telemetry();
        assert!(!probe.changed(), "same snapshot again");
        engine.handle_midi(nord_core::midi::MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 90,
        });
        engine.publish_telemetry();
        assert!(probe.changed(), "held key");

        meter.record_peak(0.5);
        assert!(probe.changed(), "sound starts");
        meter.record_peak(0.4);
        assert!(!probe.changed(), "the meter animates itself while audible");
        meter.record_peak(0.0);
        assert!(probe.changed(), "sound ends");
    }
}
