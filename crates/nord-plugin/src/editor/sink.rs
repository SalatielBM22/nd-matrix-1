//! `PanelSink`: where the shared front panel sends its edits.
//!
//! The panel (`nord-gui`) emits `AudioCommand`s through an `AudioHandle`. In the standalone app
//! the receiving end is the DSP thread (`apply_audio_command`). In the plugin the receiving end
//! is a [`ParamSink`] on the GUI thread: parameter edits become host parameter writes (so the
//! host records automation and `process()` reads them back), keybed MIDI goes to the
//! lock-free note queue, and anything else is reported as unmapped. The engine is never touched
//! from the editor.

use super::map::{enum_index, map_command};
use super::notes::NoteSender;
use super::write::{ParamWrite, ParamWriter};
use crate::fx_selectors::Mod1Sel;
use crate::loader::{LoadJob, LoadSender};
use crossbeam_channel::Receiver;
use nord_core::fx::Mod1Type;
use nord_core::midi::{cc, MidiEvent};
use nord_gui::audio::{AudioCommand, FxEdit, FxFloat, ProgramEdit};

/// What a sink did with one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SinkOutcome {
    /// This many host parameters were written.
    Params(usize),
    /// A keybed / MIDI event was queued for `process()`.
    Midi,
    /// A program, sound bank or firmware option was queued for the engine (`loader.rs`).
    Load,
    /// The load queue was full (the plugin is not processing audio); the load was dropped.
    LoadRejected,
    /// The command has no host parameter and was dropped (its control is dimmed).
    Unmapped,
}

/// Receiver of panel commands.
pub trait PanelSink {
    fn apply(&mut self, cmd: &AudioCommand) -> SinkOutcome;
}

/// Sink writing host parameters through a [`ParamWriter`] and notes into the note queue.
pub struct ParamSink<'a, W: ParamWriter> {
    pub writer: W,
    pub notes: &'a NoteSender,
    /// Where programs, sound banks and firmware options go; without it they are unmapped.
    loads: Option<&'a LoadSender>,
    scratch: Vec<ParamWrite>,
    /// Commands dropped for lack of a host parameter since creation.
    pub unmapped: u64,
    /// Note events dropped because the queue was full.
    pub dropped_notes: u64,
    /// Loads dropped because the load queue was full.
    pub dropped_loads: u64,
}

impl<'a, W: ParamWriter> ParamSink<'a, W> {
    pub fn new(writer: W, notes: &'a NoteSender) -> Self {
        Self {
            writer,
            notes,
            loads: None,
            scratch: Vec::with_capacity(16),
            unmapped: 0,
            dropped_notes: 0,
            dropped_loads: 0,
        }
    }

    /// Routes program, sound bank and firmware loads into `loads`.
    pub fn with_loads(mut self, loads: &'a LoadSender) -> Self {
        self.loads = Some(loads);
        self
    }

    fn queue_load(&mut self, job: LoadJob) -> SinkOutcome {
        let Some(loads) = self.loads else {
            self.unmapped += 1;
            return SinkOutcome::Unmapped;
        };
        match loads.push(job) {
            Ok(()) => SinkOutcome::Load,
            Err(_) => {
                self.dropped_loads += 1;
                SinkOutcome::LoadRejected
            }
        }
    }
}

/// The engine-side load a command carries, if it is one.
fn load_job(cmd: &AudioCommand) -> Option<LoadJob> {
    Some(match cmd {
        AudioCommand::LoadProgram(p) => LoadJob::Program(p.clone()),
        AudioCommand::LoadPianoSound { slot_b, sound } => LoadJob::Piano {
            slot_b: *slot_b,
            sound: sound.clone(),
        },
        AudioCommand::LoadSynthSample { layer_idx, sound } => LoadJob::Sample {
            layer: *layer_idx,
            sound: sound.clone(),
        },
        AudioCommand::SetFirmwareOptions(o) => LoadJob::Firmware(*o),
        AudioCommand::Program(ProgramEdit::LoadPreset { preset, single }) => LoadJob::Preset {
            preset: preset.clone(),
            single: *single,
        },
        _ => return None,
    })
}

impl<W: ParamWriter> PanelSink for ParamSink<'_, W> {
    fn apply(&mut self, cmd: &AudioCommand) -> SinkOutcome {
        if let Some(job) = load_job(cmd) {
            return self.queue_load(job);
        }
        // GROUP / GLOBAL: the modes the host holds before this edit (copies are baked after it).
        let sharing_before = match cmd {
            AudioCommand::Fx(FxEdit::Sharing(_)) => {
                Some(super::sharing_bake::read_sharing(&self.writer))
            }
            _ => None,
        };
        self.scratch.clear();
        let known = map_command(cmd, &mut self.scratch);
        if matches!(
            cmd,
            AudioCommand::Fx(FxEdit::Float {
                param: FxFloat::Mod1Rate,
                ..
            })
        ) {
            route_mod1_rate(&self.writer, &mut self.scratch);
        }
        let mut written = 0;
        let mut done = Vec::new();
        for w in &self.scratch {
            if self.writer.write(w) {
                written += 1;
                if matches!(w.family, "synth_b_osc_mode" | "synth_c_osc_mode")
                    || crate::program_hold::override_bit(&w.host_id()) != 0
                {
                    self.writer.arm(&w.host_id());
                }
                done.push((w.host_id(), w.plain));
            }
        }
        if matches!(cmd, AudioCommand::Fx(e) if !matches!(e, FxEdit::Sharing(_))) {
            let now = super::sharing_bake::read_sharing(&self.writer);
            super::sharing_bake::mirror(&mut self.writer, &now, &done);
        }
        if let (Some(before), AudioCommand::Fx(FxEdit::Sharing(after))) = (sharing_before, cmd) {
            super::sharing_bake::bake(&mut self.writer, &before, after);
        }
        match cmd {
            // The mod wheel is a host parameter; every other MIDI event is played. The on-screen
            // keybed and the computer keyboard send `Keyboard` events (Local Control path in the
            // standalone engine): the plugin plays those too, or no key would ever sound.
            AudioCommand::Midi(ev) | AudioCommand::Keyboard(ev) if !is_mod_wheel(ev) => {
                if !self.notes.push(*ev) {
                    self.dropped_notes += 1;
                }
                SinkOutcome::Midi
            }
            _ if known => SinkOutcome::Params(written),
            _ => {
                self.unmapped += 1;
                SinkOutcome::Unmapped
            }
        }
    }
}

/// The Mod 1 RATE knob writes the LFO rate and the Ring Mod carrier; the layer's current type says
/// which one the edit is for. A Ring Mod layer keeps its LFO rate parameter (a later host switch
/// to Tremolo or Auto Pan falls back on it), any other type keeps the carrier. A layer whose type
/// the host cannot report keeps both writes (`map_fx` already skips the rate for audio-rate values).
fn route_mod1_rate(writer: &dyn ParamWriter, writes: &mut Vec<ParamWrite>) {
    let ring_mod = enum_index::<Mod1Sel>(&Mod1Type::RingMod);
    writes.retain(|w| {
        let (Some(n), Some(ring_mod)) = (w.layer, ring_mod) else {
            return true;
        };
        let Some(kind) = writer.current(&format!("fxsel_mod1_type_{n}")) else {
            return true;
        };
        let is_ring_mod = (kind - ring_mod).abs() < 0.5;
        match w.family {
            "fxsel_mod1_rate" => !is_ring_mod,
            "fxsel_mod1_carrier" => is_ring_mod,
            _ => true,
        }
    });
}

fn is_mod_wheel(ev: &MidiEvent) -> bool {
    matches!(ev, MidiEvent::ControlChange { controller, .. } if *controller == cc::MOD_WHEEL)
}

/// Drain every pending command from the panel's channel into `sink`; returns how many.
pub fn pump(rx: &Receiver<AudioCommand>, sink: &mut dyn PanelSink) -> usize {
    let mut n = 0;
    while let Ok(cmd) = rx.try_recv() {
        sink.apply(&cmd);
        n += 1;
    }
    n
}

#[cfg(test)]
pub(super) mod test_support {
    use super::*;

    /// Records writes instead of calling the host.
    #[derive(Default)]
    pub struct Recorder {
        pub writes: Vec<ParamWrite>,
        pub known_ids: Option<std::collections::HashSet<String>>,
        pub armed: Vec<String>,
    }

    impl ParamWriter for Recorder {
        fn arm(&mut self, id: &str) {
            self.armed.push(id.to_string());
        }

        fn write(&mut self, w: &ParamWrite) -> bool {
            if let Some(ids) = &self.known_ids {
                if !ids.contains(&w.host_id()) {
                    return false;
                }
            }
            self.writes.push(*w);
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::Recorder;
    use super::*;
    use crate::editor::notes::note_queue;
    use nord_gui::audio::AudioHandle;

    #[test]
    fn param_edits_are_written_and_notes_are_queued() {
        let (tx, rx) = note_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        assert_eq!(
            sink.apply(&AudioCommand::SetMasterVolume(0.3)),
            SinkOutcome::Params(1)
        );
        let on = MidiEvent::NoteOn {
            channel: 0,
            note: 64,
            velocity: 80,
        };
        assert_eq!(sink.apply(&AudioCommand::Midi(on)), SinkOutcome::Midi);
        assert_eq!(rx.pop(), Some(on));
        assert_eq!(sink.writer.writes.len(), 1);
    }

    /// A sample picked for Synth B or C sends a per-layer mode edit (`library/poll.rs`): it
    /// writes that layer's own parameter and arms its group, and nothing of the Synth group.
    #[test]
    fn a_synth_b_or_c_pick_writes_only_that_layers_mode() {
        use nord_core::synth::SynthOscMode;
        use nord_gui::audio::{SynthEdit, SynthParam, SynthTarget};
        let (tx, _rx) = note_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        for (layer, id) in [(1, "synth_b_osc_mode"), (2, "synth_c_osc_mode")] {
            sink.writer.writes.clear();
            let edit = SynthEdit::Param(
                SynthTarget::Layer(layer),
                SynthParam::OscMode(SynthOscMode::Sample),
            );
            assert_eq!(
                sink.apply(&AudioCommand::Synth(edit)),
                SinkOutcome::Params(1)
            );
            assert_eq!(sink.writer.writes, [ParamWrite::global(id, 4.0)]);
            assert_eq!(sink.writer.armed.pop().as_deref(), Some(id));
            for cmd in [
                AudioCommand::SetLayerActive(4 + usize::from(layer), true),
                AudioCommand::SetSynthBLevel(0.8),
                AudioCommand::SetSynthCLevel(0.8),
            ] {
                sink.apply(&cmd);
            }
            for w in &sink.writer.writes {
                let group = crate::program_hold::group_of(&w.host_id());
                assert_ne!(group, Some(crate::program_hold::Group::Synth), "{w:?}");
            }
        }
    }

    #[test]
    fn the_osc_selector_writes_the_shared_mode_for_a_and_resets_b_and_c_for_all() {
        use nord_core::synth::SynthOscMode;
        use nord_gui::audio::{SynthEdit, SynthParam, SynthTarget};
        let (tx, _rx) = note_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        for (target, want) in [
            (SynthTarget::Layer(0), vec![("synth_osc_mode", 2.0)]),
            (
                SynthTarget::All,
                vec![
                    ("synth_osc_mode", 2.0),
                    ("synth_b_osc_mode", 0.0),
                    ("synth_c_osc_mode", 0.0),
                ],
            ),
        ] {
            sink.writer.writes.clear();
            let p = SynthParam::OscMode(SynthOscMode::Fm);
            sink.apply(&AudioCommand::Synth(SynthEdit::Param(target, p)));
            let got: Vec<_> = sink
                .writer
                .writes
                .iter()
                .map(|w| (w.family, w.plain))
                .collect();
            assert_eq!(got, want, "{target:?}");
        }
    }

    /// Regression: the keybed sends `AudioCommand::Keyboard`; the sink dropped it as unmapped
    /// and the plugin never made a sound.
    #[test]
    fn keyboard_events_from_the_keybed_are_queued_as_notes() {
        let (tx, rx) = note_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        let on = MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 90,
        };
        assert_eq!(sink.apply(&AudioCommand::Keyboard(on)), SinkOutcome::Midi);
        assert_eq!(rx.pop(), Some(on));
        assert_eq!(sink.unmapped, 0);
    }

    #[test]
    fn mod_wheel_cc_is_a_parameter_not_a_note_event() {
        let (tx, rx) = note_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        let out = sink.apply(&AudioCommand::Midi(MidiEvent::ControlChange {
            channel: 0,
            controller: cc::MOD_WHEEL,
            value: 64,
        }));
        assert_eq!(out, SinkOutcome::Params(1));
        assert!(rx.is_empty());
    }

    #[test]
    fn unmapped_commands_are_counted_and_do_nothing() {
        let (tx, _rx) = note_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        assert_eq!(
            sink.apply(&AudioCommand::SetRotaryEnabled(true)),
            SinkOutcome::Unmapped
        );
        assert_eq!(sink.unmapped, 1);
        assert!(sink.writer.writes.is_empty());
    }

    #[test]
    fn full_note_queue_counts_dropped_notes() {
        let (tx, _rx) = note_queue(1);
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        let on = AudioCommand::Midi(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 1,
        });
        sink.apply(&on);
        sink.apply(&on);
        assert_eq!(sink.dropped_notes, 1);
    }

    #[test]
    fn loads_are_queued_for_the_engine_and_never_written_as_parameters() {
        use crate::loader::{load_queue, LoadJob};
        let (tx, _notes) = note_queue(8);
        let (load_tx, load_rx) = load_queue(8);
        let mut sink = ParamSink::new(Recorder::default(), &tx).with_loads(&load_tx);
        let prog = AudioCommand::LoadProgram(Box::default());
        assert_eq!(sink.apply(&prog), SinkOutcome::Load);
        let piano = AudioCommand::LoadPianoSound {
            slot_b: true,
            sound: None,
        };
        assert_eq!(sink.apply(&piano), SinkOutcome::Load);
        let synth = AudioCommand::LoadSynthSample {
            layer_idx: 1,
            sound: None,
        };
        assert_eq!(sink.apply(&synth), SinkOutcome::Load);
        let fw = AudioCommand::SetFirmwareOptions(Default::default());
        assert_eq!(sink.apply(&fw), SinkOutcome::Load);
        assert!(sink.writer.writes.is_empty());
        assert!(matches!(load_rx.pop(), Some(LoadJob::Program(_))));
        assert!(matches!(
            load_rx.pop(),
            Some(LoadJob::Piano { slot_b: true, .. })
        ));
        assert!(matches!(
            load_rx.pop(),
            Some(LoadJob::Sample { layer: 1, .. })
        ));
        assert!(matches!(load_rx.pop(), Some(LoadJob::Firmware(_))));
        let preset = AudioCommand::Program(ProgramEdit::LoadPreset {
            preset: Box::new(nord_core::cbin::SectionPreset::Organ(Box::default())),
            single: None,
        });
        assert_eq!(sink.apply(&preset), SinkOutcome::Load);
        assert!(matches!(load_rx.pop(), Some(LoadJob::Preset { .. })));
        assert_eq!((sink.unmapped, sink.dropped_loads), (0, 0));
    }

    #[test]
    fn a_full_load_queue_rejects_and_counts_and_no_queue_is_unmapped() {
        use crate::loader::load_queue;
        let (tx, _notes) = note_queue(8);
        let (load_tx, _load_rx) = load_queue(1);
        let prog = AudioCommand::LoadProgram(Box::default());
        let mut sink = ParamSink::new(Recorder::default(), &tx).with_loads(&load_tx);
        assert_eq!(sink.apply(&prog), SinkOutcome::Load);
        assert_eq!(sink.apply(&prog), SinkOutcome::LoadRejected);
        assert_eq!(sink.dropped_loads, 1);

        let mut bare = ParamSink::new(Recorder::default(), &tx);
        assert_eq!(bare.apply(&prog), SinkOutcome::Unmapped);
        assert_eq!(bare.unmapped, 1);
    }

    #[test]
    fn pump_drains_the_panel_channel_through_the_sink() {
        let (handle, rx) = AudioHandle::new();
        let (tx, _notes) = note_queue(8);
        handle.send_command(AudioCommand::SetMasterVolume(0.1));
        handle.send_command(AudioCommand::SetSynthCutoff(500.0));
        let mut sink = ParamSink::new(Recorder::default(), &tx);
        assert_eq!(pump(&rx, &mut sink), 2);
        assert_eq!(sink.writer.writes.len(), 2);
        assert_eq!(pump(&rx, &mut sink), 0);
    }

    #[test]
    fn writer_failures_are_not_counted_as_written() {
        let (tx, _rx) = note_queue(8);
        let rec = Recorder {
            known_ids: Some(Default::default()),
            ..Default::default()
        };
        let mut sink = ParamSink::new(rec, &tx);
        assert_eq!(
            sink.apply(&AudioCommand::SetMasterVolume(0.3)),
            SinkOutcome::Params(0)
        );
    }

    /// A writer that holds Synth A's Delay mix and records the copies the sink bakes.
    #[derive(Default)]
    struct Baking {
        copies: Vec<(String, f32)>,
    }

    impl ParamWriter for Baking {
        fn write(&mut self, _w: &ParamWrite) -> bool {
            true
        }
        fn current(&self, id: &str) -> Option<f32> {
            (id == "fx_delay_mix_5").then_some(0.7)
        }
        fn layer_families(&self, n: u8) -> Vec<String> {
            if n == 5 {
                vec!["fx_delay_mix".into()]
            } else {
                Vec::new()
            }
        }
        fn write_id(&mut self, id: &str, plain: f32) -> bool {
            self.copies.push((id.into(), plain));
            true
        }
    }

    #[test]
    fn a_sharing_edit_bakes_the_copies_into_the_host_parameters() {
        use nord_core::engine::FxSharing;
        let (tx, _rx) = note_queue(8);
        let mut sink = ParamSink::new(Baking::default(), &tx);
        let on = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        sink.apply(&AudioCommand::Fx(FxEdit::Sharing(on)));
        assert_eq!(
            sink.writer.copies,
            [
                ("fx_delay_mix_6".to_string(), 0.7),
                ("fx_delay_mix_7".to_string(), 0.7)
            ]
        );
    }

    /// Host parameter values by id, as the editor reads them back.
    #[derive(Default)]
    struct Shown {
        values: std::collections::HashMap<String, f32>,
        writes: Vec<ParamWrite>,
    }

    impl ParamWriter for Shown {
        fn write(&mut self, w: &ParamWrite) -> bool {
            self.writes.push(*w);
            true
        }
        fn current(&self, id: &str) -> Option<f32> {
            self.values.get(id).copied()
        }
    }

    fn rate_edit(value: f32) -> AudioCommand {
        AudioCommand::Fx(FxEdit::Float {
            slot: 5,
            param: FxFloat::Mod1Rate,
            value,
        })
    }

    #[test]
    fn the_rate_knob_writes_only_the_parameter_of_the_layers_mod1_type() {
        let (tx, _rx) = note_queue(8);
        let families = |kind: Option<Mod1Type>, value: f32| {
            let mut shown = Shown::default();
            if let Some(kind) = kind {
                shown.values.insert(
                    "fxsel_mod1_type_7".into(),
                    enum_index::<Mod1Sel>(&kind).unwrap(),
                );
            }
            let mut sink = ParamSink::new(shown, &tx);
            sink.apply(&rate_edit(value));
            sink.writer
                .writes
                .iter()
                .map(|w| w.family)
                .collect::<Vec<_>>()
        };
        // Ring Mod at a pitch of 10 Hz: the LFO rate parameter is left alone
        assert_eq!(
            families(Some(Mod1Type::RingMod), 10.0),
            ["fxsel_mod1_carrier"]
        );
        // Tremolo: the carrier is left alone
        assert_eq!(families(Some(Mod1Type::Tremolo), 4.0), ["fxsel_mod1_rate"]);
        // type unknown to the host: both, as before
        assert_eq!(
            families(None, 4.0),
            ["fxsel_mod1_rate", "fxsel_mod1_carrier"]
        );
    }
}
