//! A picked Synth sample switches its layer to Sample mode (`poll.rs`).

use super::{BackupLibraryState, LibraryLoadOutcome};
use crate::audio::{apply_audio_command, AudioCommand, AudioHandle};
use crate::modern_ui::ModernUiState;
use crate::panel::Stage4PanelState;
use nord_core::engine::Stage4Engine;
use nord_core::synth::{SynthOscMode, SynthSampleSound};
use std::sync::Arc;

/// Polls one sample outcome for `layer` and returns the commands it sent.
fn pick(
    lib: &mut BackupLibraryState,
    panel: &mut Stage4PanelState,
    layer: usize,
    from_program: bool,
) -> Vec<AudioCommand> {
    let (audio, rx) = AudioHandle::new();
    let ticket = lib.next_sample_ticket(layer);
    let _ = lib.result_tx.send(LibraryLoadOutcome::SynthSample {
        key: "Samp Lib/S.nsmp4".into(),
        layer_idx: layer,
        sound: Arc::new(SynthSampleSound::new_synthetic(
            "S", 60, &[0.0; 8], 48_000.0, None, 0,
        )),
        from_program,
        ticket,
        apply_preset: false,
    });
    lib.poll_results(panel, &audio);
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn engine_modes(cmds: Vec<AudioCommand>) -> [SynthOscMode; 3] {
    let mut engine = Stage4Engine::new(48_000.0);
    let mut master = 1.0;
    for c in cmds {
        apply_audio_command(c, &mut engine, &mut master);
    }
    [
        engine.synth_a.osc_mode,
        engine.synth_b.osc_mode,
        engine.synth_c.osc_mode,
    ]
}

#[test]
fn a_picked_sample_switches_only_its_layer_to_sample_mode() {
    use SynthOscMode::{Analog, Sample};
    for (layer, want) in [
        (0, [Sample, Analog, Analog]),
        (1, [Analog, Sample, Analog]),
        (2, [Analog, Analog, Sample]),
    ] {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        let cmds = pick(&mut lib, &mut panel, layer, false);
        assert_eq!(engine_modes(cmds), want, "engine, layer {layer}");
    }
}

#[test]
fn a_picked_sample_shows_sample_mode_in_both_uis() {
    for layer in [1, 2] {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        let mut modern = ModernUiState::new(false);
        pick(&mut lib, &mut panel, layer, false);
        assert_eq!(
            panel.synth_ui.layers[layer].osc_mode(),
            SynthOscMode::Sample,
            "physical panel, layer {layer}"
        );
        modern.sync_program(&mut panel);
        assert_eq!(
            modern.synth_view[layer - 1].osc_mode,
            SynthOscMode::Sample,
            "modern view, layer {layer}"
        );
        // Applied once: a later OSC selector choice stays.
        modern.synth_view[layer - 1].osc_mode = SynthOscMode::Fm;
        modern.sync_program(&mut panel);
        assert_eq!(modern.synth_view[layer - 1].osc_mode, SynthOscMode::Fm);
    }
}

#[test]
fn a_program_sample_load_leaves_the_modes_alone() {
    for layer in [1, 2] {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        let mut modern = ModernUiState::new(false);
        let cmds = pick(&mut lib, &mut panel, layer, true);
        assert_eq!(engine_modes(cmds), [SynthOscMode::Analog; 3]);
        modern.sync_program(&mut panel);
        assert_eq!(modern.synth_view[layer - 1].osc_mode, SynthOscMode::Analog);
        assert_eq!(
            panel.synth_ui.layers[layer].osc_mode(),
            SynthOscMode::Analog
        );
    }
}

#[test]
fn a_program_loaded_after_a_pick_wins_in_the_modern_view() {
    let mut lib = BackupLibraryState::new();
    let mut panel = Stage4PanelState::default();
    let mut modern = ModernUiState::new(false);
    pick(&mut lib, &mut panel, 1, false);
    panel.apply_program(&nord_core::cbin::ProgramDecoded::default());
    modern.sync_program(&mut panel);
    assert_eq!(modern.synth_view[0].osc_mode, SynthOscMode::Analog);
}

fn levels(panel: &Stage4PanelState) -> [f32; 3] {
    [
        panel.synth_a_level,
        panel.synth_b_level,
        panel.synth_c_level,
    ]
}

#[test]
fn a_pick_raises_a_layer_only_from_zero_and_program_loads_never() {
    for layer in 0..3 {
        for (before, from_program, after) in
            [(0.0, false, 0.8), (0.02, false, 0.02), (0.0, true, 0.0)]
        {
            let mut lib = BackupLibraryState::new();
            let mut panel = Stage4PanelState {
                synth_a_level: before,
                synth_b_level: before,
                synth_c_level: before,
                ..Default::default()
            };
            let cmds = pick(&mut lib, &mut panel, layer, from_program);
            assert_eq!(levels(&panel)[layer], after, "layer {layer}, from {before}");
            let sent = cmds.iter().any(|c| {
                matches!(
                    c,
                    AudioCommand::SetSynthLevel(_)
                        | AudioCommand::SetSynthBLevel(_)
                        | AudioCommand::SetSynthCLevel(_)
                )
            });
            assert_eq!(sent, before != after);
        }
    }
}

#[test]
fn a_synth_preset_loaded_after_a_pick_wins_in_the_modern_view() {
    use nord_core::cbin::{SectionPreset, SynthPresetDecoded};
    let mut lib = BackupLibraryState::new();
    let mut panel = Stage4PanelState::default();
    let mut modern = ModernUiState::new(false);
    pick(&mut lib, &mut panel, 1, false);
    pick(&mut lib, &mut panel, 2, false);
    let preset = SectionPreset::Synth(Box::<SynthPresetDecoded>::default());
    panel.apply_section_preset(&preset, None);
    modern.sync_program(&mut panel);
    assert_eq!(
        modern.synth_view.map(|v| v.osc_mode),
        [SynthOscMode::Analog; 2]
    );
}

#[test]
fn a_preset_sound_leaves_the_layer_switches_and_modes_to_the_preset() {
    for layer in 0..3 {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        let (audio, rx) = AudioHandle::new();
        let ticket = lib.next_sample_ticket(layer);
        lib.preset_sample_ticket[layer] = ticket;
        let _ = lib.result_tx.send(LibraryLoadOutcome::SynthSample {
            key: "Samp Lib/S.nsmp4".into(),
            layer_idx: layer,
            sound: Arc::new(SynthSampleSound::new_synthetic(
                "S", 60, &[0.0; 8], 48_000.0, None, 0,
            )),
            from_program: false,
            ticket,
            apply_preset: false,
        });
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = rx.try_iter().collect();
        assert!(
            matches!(cmds[..], [AudioCommand::LoadSynthSample { .. }]),
            "layer {layer}: {cmds:?}"
        );
        // The preset names this bank itself: it is not a hand pick to save.
        assert_eq!(lib.take_picked_banks(), <[Option<String>; 5]>::default());
    }
    for slot_b in [false, true] {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        let (audio, rx) = AudioHandle::new();
        let ticket = lib.next_piano_ticket(slot_b);
        let _ = lib.result_tx.send(LibraryLoadOutcome::Piano {
            key: "Piano/P.npno".into(),
            slot_b,
            sound: Arc::new(nord_core::piano::NpnoSound::new_synthetic(
                "P", 60, &[0.0; 8], 48_000.0,
            )),
            from_program: false,
            ticket,
            from_preset: true,
        });
        lib.poll_results(&mut panel, &audio);
        let cmds: Vec<_> = rx.try_iter().collect();
        assert!(
            matches!(cmds[..], [AudioCommand::LoadPianoSound { .. }]),
            "slot_b {slot_b}: {cmds:?}"
        );
        // The preset names this bank itself: it is not a hand pick to save.
        assert_eq!(lib.take_picked_banks(), <[Option<String>; 5]>::default());
    }
}

#[test]
fn a_superseded_or_undone_preset_piano_is_not_installed() {
    for undone in [false, true] {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        let (audio, rx) = AudioHandle::new();
        let ticket = lib.next_piano_ticket(false);
        if undone {
            panel.preset_undone_at = crate::panel::ui_state::next_order();
        } else {
            lib.next_piano_ticket(false);
        }
        let _ = lib.result_tx.send(LibraryLoadOutcome::Piano {
            key: "Piano/P.npno".into(),
            slot_b: false,
            sound: Arc::new(nord_core::piano::NpnoSound::new_synthetic(
                "P", 60, &[0.0; 8], 48_000.0,
            )),
            from_program: false,
            ticket,
            from_preset: true,
        });
        lib.poll_results(&mut panel, &audio);
        assert!(rx.try_iter().next().is_none(), "undone {undone}");
    }
}
