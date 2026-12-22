//! Result polling: dispatches decoded background jobs to the audio thread and panel state.

use super::{BackupLibraryState, LibraryLoadOutcome};
use crate::audio::{AudioCommand, AudioHandle, PianoEdit, SynthEdit, SynthParam, SynthTarget};
use crate::panel::{LoadRequest, Stage4PanelState};
use nord_core::cbin::PresetSection;
use nord_core::piano::PianoCategory;
use nord_core::synth::SynthOscMode;
use std::sync::Arc;

/// ASSUMED: level a pick gives a layer at 0, the value Synth A has had since the library loader.
/// Neither the manual nor the firmware research shows a sample load moving a level.
const PICK_LEVEL: f32 = 0.8;

impl BackupLibraryState {
    /// Hands the backup names to the Program area (LIST, Preset Library, Num order) and runs the
    /// load requests it queued (program dial, program buttons, preset browser).
    pub fn sync_program_panel(&mut self, panel: &mut Stage4PanelState, audio: &AudioHandle) {
        panel
            .program_ui
            .sync_catalog(&self.programs, &self.pianos, &self.samples);
        if self.synced_layout_rev != self.layout_rev {
            panel.program_ui.library.set_factory(&self.program_slots);
            for s in PresetSection::ALL {
                let slots: Vec<(u16, String)> = self
                    .preset_slots
                    .iter()
                    .filter(|(sec, _, _)| *sec == s)
                    .map(|(_, i, n)| (*i, n.clone()))
                    .collect();
                panel.program_ui.library.presets.set_factory(s, &slots);
            }
            panel.program_ui.organize.reset();
            self.synced_layout_rev = self.layout_rev;
        }
        for req in panel.program_ui.take_requests() {
            match req {
                LoadRequest::Program(entry) => self.load_program_entry(&entry, panel, audio),
                LoadRequest::Piano { entry, slot_b } => {
                    self.piano_slot_b = slot_b;
                    self.request_piano_entry(&entry);
                }
                LoadRequest::Sample {
                    entry,
                    layer,
                    keep_edits,
                } => {
                    self.synth_layer_idx = layer.min(2);
                    if keep_edits {
                        self.request_sample_entry_keep_edits(&entry);
                    } else {
                        self.request_sample_entry(&entry);
                    }
                }
                LoadRequest::Preset {
                    section,
                    entry,
                    single,
                } => self.load_preset_entry(section, &entry, single, panel, audio),
            }
        }
    }

    /// Applies the Program Change received on the Global channel and the Program Up / Down
    /// presses of the pedals (`HostRequests`, posted by the audio thread).
    fn poll_host_requests(&mut self, panel: &mut Stage4PanelState, audio: &AudioHandle) {
        let cell = audio.telemetry().cell();
        let mailbox = cell.requests();
        if let Some(req) = mailbox.take_program() {
            for cmd in panel.program_ui.apply_program_change(req) {
                audio.send_command(cmd);
            }
        }
        let step = mailbox.take_step();
        if step != 0 {
            for cmd in panel.program_ui.step_program(step) {
                audio.send_command(cmd);
            }
        }
    }

    /// Polls decoded results from background threads and dispatches them to `AudioHandle` and `Stage4PanelState`.
    pub fn poll_results(&mut self, panel: &mut Stage4PanelState, audio: &AudioHandle) {
        self.poll_host_requests(panel, audio);
        self.sync_program_panel(panel, audio);
        while let Ok(outcome) = self.result_rx.try_recv() {
            self.pending_jobs = self.pending_jobs.saturating_sub(1);
            match outcome {
                LibraryLoadOutcome::Program { title, mut program } => {
                    program.name = title.clone();
                    panel.apply_program(&program);
                    audio.send_command(AudioCommand::LoadProgram(program));
                    panel.program_ui.mark_clean();
                    self.error_message = None;
                    self.status_message = format!("Program: {title}");
                }
                LibraryLoadOutcome::Piano {
                    key,
                    slot_b,
                    sound,
                    from_program,
                    ticket,
                    from_preset,
                } => {
                    // Superseded by a newer request, or its preset was undone: install nothing.
                    if ticket != self.piano_ticket[usize::from(slot_b)]
                        || from_preset && ticket < panel.preset_undone_at
                    {
                        continue;
                    }
                    if from_program {
                        panel.program_ui.mark_clean(); // follows a program load
                    }
                    let sound_name = sound.name.clone();
                    let zones = sound.strokes.len();
                    // The panel type follows the model on the focused layer: header type of the
                    // file, else the archive folder; the engine type drives the timbre sets.
                    let category = sound
                        .category
                        .or_else(|| PianoCategory::from_entry_path(&key));
                    // A preset already set its own layers: its sound must not write them again
                    // (in the plugin such a write hands the group back to the host values).
                    if let Some(c) = category {
                        if slot_b == (panel.piano_ui.focus == 1) {
                            panel.piano_cat = c;
                            if !from_preset {
                                audio.send_command(AudioCommand::Piano(PianoEdit::Category(c)));
                            }
                        }
                    }
                    if !from_program && !from_preset {
                        self.note_picked_bank(usize::from(slot_b), &key);
                    }
                    if let Some(prev) = self.piano_cache.insert(key, Arc::clone(&sound)) {
                        self.retired_pianos.push(prev);
                    }
                    audio.send_command(AudioCommand::LoadPianoSound {
                        slot_b,
                        sound: Some(sound),
                    });
                    if !slot_b {
                        panel.loaded_piano_name = Some(sound_name.clone());
                        if !from_program && !from_preset {
                            panel.piano_a_active = true;
                            audio.send_command(AudioCommand::SetLayerActive(2, true));
                        }
                    } else {
                        panel.loaded_piano_b_name = Some(sound_name.clone());
                        if !from_program && !from_preset {
                            panel.piano_b_active = true;
                            audio.send_command(AudioCommand::SetLayerActive(3, true));
                        }
                    }
                    let slot_lbl = if slot_b { "Piano B" } else { "Piano A" };
                    self.error_message = None;
                    self.status_message =
                        format!("{slot_lbl}: {sound_name} ({zones} decoded strokes)");
                }
                LibraryLoadOutcome::SynthSample {
                    key,
                    layer_idx,
                    sound,
                    from_program,
                    ticket,
                    apply_preset,
                } => {
                    if ticket != self.sample_ticket[layer_idx.min(2)]
                        || ticket < panel.program_ui.recall_seq
                        || ticket == self.preset_sample_ticket[layer_idx.min(2)]
                            && ticket < panel.preset_undone_at
                    {
                        // A newer load of this layer, a program or a Synth preset superseded this
                        // request while it decoded: install nothing (the audio and its preset
                        // belong together, newest request wins). The sound is not cached either:
                        // the cache key has no source, so a decode of a backup that was closed in
                        // the meantime must not answer a later request.
                        continue;
                    }
                    if from_program {
                        panel.program_ui.mark_clean(); // follows a program load
                    }
                    let sound_name = sound.name.clone();
                    let zones = sound.zones.len();
                    let from_preset = ticket == self.preset_sample_ticket[layer_idx.min(2)];
                    if apply_preset && self.apply_sample_presets {
                        // Normal load (manual p.29): the sample's own preset goes into the layer.
                        panel
                            .synth_ui
                            .apply_sample_preset(layer_idx, sound.style.as_ref());
                        for e in panel.synth_ui.take_edits() {
                            audio.send_command(AudioCommand::Synth(e));
                        }
                        if layer_idx == 0 {
                            // The modern UI reads layer A from the older panel fields (cutoff,
                            // envelope), which only the physical bay re-exports: mirror them.
                            let l = &panel.synth_ui.layers[0];
                            panel.synth_cutoff = l.cutoff_hz;
                            panel.synth_resonance = l.resonance;
                            panel.synth_drive = l.drive_value();
                            panel.synth_attack = l.amp_env.attack;
                            panel.synth_decay = l.amp_env.decay;
                            panel.synth_release = l.amp_env.release;
                        }
                    }
                    if !from_program && !from_preset {
                        self.note_picked_bank(2 + layer_idx.min(2), &key);
                    }
                    if let Some(prev) = self.sample_cache.insert(key, Arc::clone(&sound)) {
                        self.retired_samples.push(prev);
                    }
                    audio.send_command(AudioCommand::LoadSynthSample {
                        layer_idx,
                        sound: Some(sound),
                    });
                    if layer_idx == 0 {
                        panel.loaded_sample_name = Some(sound_name.clone());
                        if !from_program && !from_preset {
                            panel.synth_a_active = true;
                            panel.synth_osc_mode = SynthOscMode::Sample;
                            audio.send_command(AudioCommand::SetLayerActive(4, true));
                            audio.send_command(AudioCommand::SetSynthOscMode(SynthOscMode::Sample));
                        }
                    } else {
                        panel.loaded_sample_bc_names[(layer_idx - 1).min(1)] =
                            Some(sound_name.clone());
                        if !from_program && !from_preset {
                            let layer = layer_idx.min(2);
                            if layer == 1 {
                                panel.synth_b_active = true;
                                audio.send_command(AudioCommand::SetLayerActive(5, true));
                            } else {
                                panel.synth_c_active = true;
                                audio.send_command(AudioCommand::SetLayerActive(6, true));
                            }
                            // The pick switches this layer to Sample mode, as for layer A.
                            panel.synth_ui.layers[layer].set_osc_mode(SynthOscMode::Sample);
                            panel.synth_sample_picks[layer - 1] = true;
                            audio.send_command(AudioCommand::Synth(SynthEdit::Param(
                                SynthTarget::Layer(layer as u8),
                                SynthParam::OscMode(SynthOscMode::Sample),
                            )));
                        }
                    }
                    // A pick on a silent layer raises it. A program or preset stores its own
                    // level, 0 included.
                    let layer = layer_idx.min(2);
                    if !from_program && !from_preset {
                        let (level, command): (_, fn(f32) -> AudioCommand) = match layer {
                            0 => (&mut panel.synth_a_level, AudioCommand::SetSynthLevel),
                            1 => (&mut panel.synth_b_level, AudioCommand::SetSynthBLevel),
                            _ => (&mut panel.synth_c_level, AudioCommand::SetSynthCLevel),
                        };
                        if *level == 0.0 {
                            *level = PICK_LEVEL;
                            audio.send_command(command(PICK_LEVEL));
                        }
                    }
                    let slot_lbl = ["Synth A", "Synth B", "Synth C"][layer];
                    self.error_message = None;
                    self.status_message =
                        format!("{slot_lbl}: {sound_name} ({zones} decoded zones)");
                }
                LibraryLoadOutcome::Error(err) => {
                    self.load_errors.push(err.clone());
                    self.error_message = Some(err);
                }
            }
        }
        self.reap_retired_sounds();
        self.sync_toasts(panel);
    }

    /// Hands the firmware messages the loads raised to the Program OLED, and keeps
    /// `Please wait...` up while a decode runs.
    fn sync_toasts(&mut self, panel: &mut Stage4PanelState) {
        let ui = &mut panel.program_ui;
        for m in self.notices.drain(..) {
            ui.show(m);
        }
        if self.pending_jobs > 0 {
            ui.show_wait();
        } else {
            ui.clear_wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panel::FwMessage;

    #[test]
    fn host_requests_move_the_program_area_and_send_the_commands() {
        use nord_core::engine::ProgramRequest;
        let mut lib = BackupLibraryState::new();
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        let cell = audio.telemetry().cell();
        cell.requests().post_program(ProgramRequest {
            bank_msb: 0,
            bank_lsb: 1,
            program: 4,
            bank_selected: true,
        });
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.program_ui.loc.index(), 128 + 4);
        cell.requests().post_step(2);
        cell.requests().post_step(-1);
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.program_ui.loc.index(), 128 + 5, "net +1 step");
    }

    #[test]
    fn test_program_panel_receives_names_and_its_requests_are_run() {
        let mut lib = BackupLibraryState::new();
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.programs = vec!["Program/Bank A/One.ns4p".to_string()];
        lib.pianos = vec!["Piano/p.npno".to_string()];
        lib.sync_program_panel(&mut panel, &audio);
        assert_eq!(panel.program_ui.catalog.programs.len(), 1);
        panel
            .program_ui
            .requests
            .push(LoadRequest::Program("Program/Bank A/One.ns4p".into()));
        panel.program_ui.requests.push(LoadRequest::Piano {
            entry: "Piano/p.npno".into(),
            slot_b: true,
        });
        lib.sync_program_panel(&mut panel, &audio);
        assert!(panel.program_ui.requests.is_empty(), "queue drained");
        assert!(lib.piano_slot_b, "slot B was requested");
        assert!(
            lib.error_message.is_some(),
            "no archive open is reported, not dropped"
        );
    }

    #[test]
    fn test_poll_results_reports_error_outcome() {
        let mut lib = BackupLibraryState::new();
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.pending_jobs = 1;
        let _ = lib
            .result_tx
            .send(LibraryLoadOutcome::Error("boom".to_string()));
        lib.poll_results(&mut panel, &audio);
        assert_eq!(lib.pending_jobs, 0);
        assert_eq!(lib.error_message.as_deref(), Some("boom"));
    }

    #[test]
    fn an_error_followed_by_a_success_in_one_poll_stays_queued_for_the_ui() {
        let mut lib = BackupLibraryState::new();
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.pending_jobs = 2;
        let _ = lib
            .result_tx
            .send(LibraryLoadOutcome::Error("missing sample".to_string()));
        let _ = lib.result_tx.send(piano_outcome("loose.npno", false, None));
        lib.poll_results(&mut panel, &audio);
        assert_eq!(lib.error_message, None, "the success cleared the message");
        assert_eq!(
            lib.load_errors,
            ["missing sample"],
            "the queue keeps the error"
        );
    }

    #[test]
    fn test_running_decode_shows_please_wait_and_notices_show_not_found() {
        let mut lib = BackupLibraryState::new();
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.pending_jobs = 1;
        lib.poll_results(&mut panel, &audio);
        assert_eq!(
            panel.program_ui.message.as_ref().unwrap().0,
            "Please wait..."
        );
        lib.pending_jobs = 0;
        lib.poll_results(&mut panel, &audio);
        assert!(panel.program_ui.message.is_none(), "wait goes with the job");
        lib.notices.push(FwMessage::SampleNotFound);
        lib.pending_jobs = 1;
        lib.poll_results(&mut panel, &audio);
        assert_eq!(
            panel.program_ui.message.as_ref().unwrap().0,
            "Sample not found"
        );
    }

    fn piano_outcome(
        key: &str,
        slot_b: bool,
        header_type: Option<PianoCategory>,
    ) -> LibraryLoadOutcome {
        let mut sound = nord_core::piano::NpnoSound::new_synthetic("x", 60, &[0.1; 64], 48_000.0);
        sound.category = header_type;
        LibraryLoadOutcome::Piano {
            key: key.to_string(),
            slot_b,
            sound: Arc::new(sound),
            from_program: false,
            ticket: 0,
            from_preset: false,
        }
    }

    #[test]
    fn test_loaded_piano_sets_the_panel_and_engine_type() {
        let mut lib = BackupLibraryState::new();
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        // The archive folder decides when the sound has no header type.
        lib.pending_jobs = 2;
        let _ = lib
            .result_tx
            .send(piano_outcome("Piano/Electric/x.npno", false, None));
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.piano_cat, PianoCategory::Electric);
        assert!(rx.try_iter().any(|c| matches!(
            c,
            AudioCommand::Piano(PianoEdit::Category(PianoCategory::Electric))
        )));
        // The header type wins; a model for the unfocused layer B leaves the type alone.
        let _ = lib
            .result_tx
            .send(piano_outcome("loose.npno", true, Some(PianoCategory::Clav)));
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.piano_cat, PianoCategory::Electric);
        let _ = lib.result_tx.send(piano_outcome(
            "loose.npno",
            false,
            Some(PianoCategory::Clav),
        ));
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.piano_cat, PianoCategory::Clav);
    }

    #[test]
    fn each_layer_keeps_its_own_sound_name() {
        let mut lib = BackupLibraryState::new();
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        let _ = lib.result_tx.send(piano_outcome("a.npno", false, None));
        lib.poll_results(&mut panel, &audio);
        panel.loaded_piano_name = Some("Grand".into());
        let _ = lib.result_tx.send(piano_outcome("b.npno", true, None));
        for layer_idx in [1, 2] {
            let ticket = lib.next_sample_ticket(layer_idx);
            let _ = lib.result_tx.send(LibraryLoadOutcome::SynthSample {
                key: format!("s{layer_idx}"),
                layer_idx,
                sound: styled_sound(),
                from_program: false,
                ticket,
                apply_preset: false,
            });
        }
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.piano_name(0), Some("Grand"), "B leaves A alone");
        assert_eq!(panel.piano_name(1), Some("x"));
        assert_eq!(panel.sample_name(0), None);
        assert_eq!(panel.sample_name(1), Some("S"));
        assert_eq!(panel.sample_name(2), Some("S"));
    }

    /// A Synth edit other than the oscillator mode, which every user pick sends.
    fn is_preset_edit(c: &AudioCommand) -> bool {
        use crate::audio::{SynthEdit, SynthParam};
        matches!(c, AudioCommand::Synth(e)
            if !matches!(e, SynthEdit::Param(_, SynthParam::OscMode(_))))
    }

    fn styled_sound() -> Arc<nord_core::synth::SynthSampleSound> {
        let mut sound = nord_core::synth::SynthSampleSound::new_synthetic(
            "S", 60, &[0.0; 8], 48_000.0, None, 0,
        );
        sound.style = Some(nord_core::cbin::SampleStyle {
            amp_velocity: 1,
            release_knob: 23,
            vibrato_rate_raw: 43,
        });
        Arc::new(sound)
    }

    fn sample_commands(keep_edits: bool) -> Vec<AudioCommand> {
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        panel.program_ui.requests.push(LoadRequest::Sample {
            entry: "Samp Lib/S.nsmp4".into(),
            layer: 1,
            keep_edits,
        });
        lib.sync_program_panel(&mut panel, &audio);
        lib.poll_results(&mut panel, &audio);
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn a_normal_sample_load_writes_the_samples_own_preset_into_its_layer() {
        use crate::audio::{SynthEdit, SynthParam, SynthTarget};
        let cmds = sample_commands(false);
        let has = |p: SynthParam| {
            cmds.iter().any(|c| {
                matches!(c, AudioCommand::Synth(SynthEdit::Param(SynthTarget::Layer(1), q)) if *q == p)
            })
        };
        assert!(has(SynthParam::AmpRelease(0.05)), "release knob 23 = 50 ms");
        assert!(has(SynthParam::AmpVelocity(1.0 / 3.0)));
        assert!(has(SynthParam::LfoAmount(0.0)));
        assert!(cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::LoadSynthSample { layer_idx: 1, .. })));
    }

    #[test]
    fn a_normal_load_of_layer_a_mirrors_the_preset_into_the_fields_the_modern_ui_reads() {
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, _rx) = AudioHandle::new();
        let mut panel = Stage4PanelState {
            synth_cutoff: 600.0,
            synth_release: 9.0,
            ..Default::default()
        };
        panel.program_ui.requests.push(LoadRequest::Sample {
            entry: "Samp Lib/S.nsmp4".into(),
            layer: 0,
            keep_edits: false,
        });
        lib.sync_program_panel(&mut panel, &audio);
        lib.poll_results(&mut panel, &audio);
        assert_eq!(panel.synth_cutoff, 15_000.0, "filter wide open");
        assert_eq!(panel.synth_release, 0.05, "release knob 23");
        assert_eq!(panel.synth_attack, 0.0005);
    }

    #[test]
    fn a_sample_request_after_a_stored_recall_keeps_its_preset() {
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        panel
            .program_ui
            .select_loc(crate::panel::bay_program::store::ProgLoc::from_index(5));
        // the sample request follows the recall and is queued before the next poll
        lib.request_sample_entry("Samp Lib/S.nsmp4");
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(
            cmds.iter()
                .any(|c| matches!(c, AudioCommand::LoadSynthSample { .. })),
            "the newer sample installs: {cmds:?}"
        );
    }

    #[test]
    fn a_stored_program_recall_supersedes_a_sample_decode_in_flight() {
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.request_sample_entry("Samp Lib/S.nsmp4");
        // a stored program is recalled (no `load_program_entry`) before the outcome is polled
        panel
            .program_ui
            .select_loc(crate::panel::bay_program::store::ProgLoc::from_index(5));
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, AudioCommand::LoadSynthSample { .. })),
            "the recall superseded the decode: {cmds:?}"
        );
    }

    #[test]
    fn a_program_load_after_a_normal_sample_request_stops_its_preset_from_landing() {
        use crate::audio::{SynthEdit, SynthParam, SynthTarget};
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        // the decode of a normal load is queued (cached: the outcome is already in the channel)
        lib.request_sample_entry("Samp Lib/S.nsmp4");
        // a program load starts before the outcome is polled
        lib.invalidate_sample_presets();
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, AudioCommand::LoadSynthSample { .. })),
            "the superseded request installs nothing: {cmds:?}"
        );
        assert!(
            !cmds.iter().any(|c| matches!(
                c,
                AudioCommand::Synth(SynthEdit::Param(
                    SynthTarget::Layer(0),
                    SynthParam::AmpRelease(_)
                ))
            )),
            "the superseded preset must not overwrite the program: {cmds:?}"
        );
    }

    fn dropped_program_bytes() -> Vec<u8> {
        nord_core::cbin::ProgramDecoded::default()
            .to_cbin_file(0, 0)
            .unwrap()
            .to_bytes()
    }

    /// Commands after polling the two outcomes of a dropped `.ns4p` file and a cached normal
    /// sample load, requested in the given order.
    fn dropped_program_and_sample(sample_first: bool) -> Vec<AudioCommand> {
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        if sample_first {
            lib.request_sample_entry("Samp Lib/S.nsmp4");
            lib.load_dropped_bytes("Dropped.ns4p", &dropped_program_bytes());
        } else {
            lib.load_dropped_bytes("Dropped.ns4p", &dropped_program_bytes());
            lib.request_sample_entry("Samp Lib/S.nsmp4");
        }
        lib.poll_results(&mut panel, &audio);
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    fn has_preset_edit(cmds: &[AudioCommand]) -> bool {
        use crate::audio::{SynthEdit, SynthParam, SynthTarget};
        cmds.iter().any(|c| {
            matches!(
                c,
                AudioCommand::Synth(SynthEdit::Param(
                    SynthTarget::Layer(0),
                    SynthParam::AmpRelease(_)
                ))
            )
        })
    }

    #[test]
    fn a_dropped_program_queued_after_a_normal_sample_request_wins() {
        let cmds = dropped_program_and_sample(true);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::LoadProgram(_))));
        assert!(
            !has_preset_edit(&cmds),
            "the older sample preset must not overwrite the program: {cmds:?}"
        );
    }

    #[test]
    fn a_normal_sample_request_after_a_dropped_program_still_brings_its_preset() {
        let cmds = dropped_program_and_sample(false);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::LoadProgram(_))));
        assert!(
            has_preset_edit(&cmds),
            "the later request keeps its preset (request order): {cmds:?}"
        );
    }

    #[test]
    fn a_keep_edits_load_after_a_normal_request_stops_the_older_preset() {
        use crate::audio::{SynthEdit, SynthParam, SynthTarget};
        let mut lib = BackupLibraryState::new();
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        lib.request_sample_entry("Samp Lib/S.nsmp4");
        lib.request_sample_entry_keep_edits("Samp Lib/S.nsmp4");
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(
            cmds.iter()
                .filter(|c| matches!(c, AudioCommand::LoadSynthSample { .. }))
                .count(),
            1,
            "only the newest request (KEEP EDITS) installs its audio"
        );
        assert!(
            !cmds.iter().any(|c| matches!(
                c,
                AudioCommand::Synth(SynthEdit::Param(
                    SynthTarget::Layer(0),
                    SynthParam::AmpRelease(_)
                ))
            )),
            "KEEP EDITS superseded the normal load: {cmds:?}"
        );
    }

    #[test]
    fn two_requests_of_a_layer_finishing_out_of_order_install_only_the_newest() {
        let mut lib = BackupLibraryState::new();
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        let newest = styled_sound();
        let mut older = nord_core::synth::SynthSampleSound::new_synthetic(
            "Old", 60, &[0.0; 8], 48_000.0, None, 0,
        );
        older.style = None;
        // two uncached decodes of layer 0: the later request finishes first, the earlier one after
        let t_old = lib.next_sample_ticket(0);
        let t_new = lib.next_sample_ticket(0);
        let outcome = |name: &str, sound, ticket| LibraryLoadOutcome::SynthSample {
            key: name.into(),
            layer_idx: 0,
            sound,
            from_program: false,
            ticket,
            apply_preset: true,
        };
        let _ = lib
            .result_tx
            .send(outcome("new", Arc::clone(&newest), t_new));
        let _ = lib.result_tx.send(outcome("old", Arc::new(older), t_old));
        lib.poll_results(&mut panel, &audio);
        let loads: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|c| match c {
                AudioCommand::LoadSynthSample { sound: Some(s), .. } => Some(s.name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(
            loads,
            ["S"],
            "the stale older decode installs nothing: {loads:?}"
        );
        assert!(
            !lib.sample_cache.contains_key("old"),
            "a superseded decode is not cached either"
        );
    }

    #[test]
    fn with_sample_presets_switched_off_a_normal_load_installs_the_audio_only() {
        let mut lib = BackupLibraryState::new();
        lib.apply_sample_presets = false;
        lib.sample_cache
            .insert("Samp Lib/S.nsmp4".into(), styled_sound());
        let (audio, rx) = AudioHandle::new();
        let mut panel = Stage4PanelState::default();
        panel.program_ui.requests.push(LoadRequest::Sample {
            entry: "Samp Lib/S.nsmp4".into(),
            layer: 1,
            keep_edits: false,
        });
        lib.sync_program_panel(&mut panel, &audio);
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::LoadSynthSample { layer_idx: 1, .. })));
        assert!(
            !cmds.iter().any(is_preset_edit),
            "the plugin owns the layer's values: {cmds:?}"
        );
    }

    #[test]
    fn keep_edits_loads_the_audio_and_nothing_else() {
        let cmds = sample_commands(true);
        assert!(cmds
            .iter()
            .any(|c| matches!(c, AudioCommand::LoadSynthSample { layer_idx: 1, .. })));
        assert!(
            !cmds.iter().any(is_preset_edit),
            "no preset edits: {cmds:?}"
        );
    }
}
