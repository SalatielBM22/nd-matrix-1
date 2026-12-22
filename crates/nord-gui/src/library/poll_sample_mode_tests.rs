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
    let (audio, rx) = AudioHandle::standalone();
    pick_with(lib, panel, layer, from_program, &audio);
    std::iter::from_fn(|| rx.try_recv().ok()).collect()
}

fn pick_with(
    lib: &mut BackupLibraryState,
    panel: &mut Stage4PanelState,
    layer: usize,
    from_program: bool,
    audio: &AudioHandle,
) {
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
    lib.poll_results(panel, audio);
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

#[test]
fn the_plugin_keeps_its_shared_mode_on_a_b_or_c_pick() {
    use crate::audio::{SynthEdit, SynthParam};
    for layer in [1, 2] {
        let mut lib = BackupLibraryState::new();
        let mut panel = Stage4PanelState::default();
        // The plugin editor's handle has no control link.
        let (audio, rx) = AudioHandle::new();
        pick_with(&mut lib, &mut panel, layer, false, &audio);
        assert!(!std::iter::from_fn(|| rx.try_recv().ok()).any(|c| matches!(
            c,
            AudioCommand::Synth(SynthEdit::Param(_, SynthParam::OscMode(_)))
        )));
        assert_eq!(panel.synth_sample_picks, [false; 2]);
        assert_eq!(
            panel.synth_ui.layers[layer].osc_mode(),
            SynthOscMode::Analog
        );
    }
}

#[test]
fn a_preset_loaded_after_a_pick_wins_in_the_modern_view() {
    let mut lib = BackupLibraryState::new();
    let mut panel = Stage4PanelState::default();
    let mut modern = ModernUiState::new(false);
    pick(&mut lib, &mut panel, 1, false);
    let preset = nord_core::cbin::SectionPreset::Synth(Default::default());
    panel.apply_section_preset(&preset, None);
    modern.sync_program(&mut panel);
    assert_eq!(modern.synth_view[0].osc_mode, SynthOscMode::Analog);
}
