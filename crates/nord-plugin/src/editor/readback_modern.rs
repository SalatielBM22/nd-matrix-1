//! Read-back for what only the Modern UI keeps (`ModernUiState`), next to `readback.rs`.
//!
//! GUI thread only, atomic loads, like the panel read-back.

use super::index::ParamIndex;
use super::readback::osc_mode;
use nord_gui::panel::Stage4PanelState;

/// Host values of the controls only the modern GUI keeps (TRANSP, LAYER SCENE, SPLIT): without
/// this a project load or automation moves the sound but not the chips, and the next click
/// writes from the stale value (transpose restored to +5 would step to +1).
pub fn sync_modern_from_params(
    idx: &ParamIndex,
    modern: &mut nord_gui::modern_ui::ModernUiState,
    s: &mut Stage4PanelState,
) {
    if let Some(v) = idx.shown("prog_transpose") {
        modern.transpose = (v.round() as i32).clamp(-6, 6) as i8;
    }
    if let Some(v) = idx.shown("layer_scene_ii") {
        modern.scene_ii = v >= 0.5;
    }
    if let Some(v) = idx.shown("split_enabled") {
        s.split_active = v >= 0.5;
    }
    // Scanner of Organ A: on/off follows the host; the mode follows any non-Off value and is
    // kept across an off/on toggle.
    if let Some(v) = idx.shown("organx_scanner_1") {
        let mode = crate::organ_params::scanner_from_index(v.round() as i32);
        s.scanner_on = mode != nord_core::organ::ScannerMode::Off;
        if s.scanner_on {
            s.scanner_mode = mode;
        }
    }
    sync_synth_layer_modes(idx, modern, s);
    sync_synth_layer_knobs(idx, modern);
}

/// The host has one filter and envelope for all three Synth layers (`sync_synth`), so the B and C
/// views show them like layer A does. While a loaded program owns a control (`shown` is `None`)
/// they keep the program's per-layer value.
fn sync_synth_layer_knobs(idx: &ParamIndex, modern: &mut nord_gui::modern_ui::ModernUiState) {
    for v in &mut modern.synth_view {
        for (slot, id) in [
            (&mut v.cutoff, "synth_filter_cutoff"),
            (&mut v.resonance, "synth_filter_resonance"),
            (&mut v.drive, "synth_filter_drive"),
            (&mut v.attack, "synth_attack"),
            (&mut v.decay, "synth_decay"),
            (&mut v.release, "synth_release"),
        ] {
            if let Some(value) = idx.shown(id) {
                *slot = value;
            }
        }
    }
}

/// Synth B and C views and panel layers follow their mode parameter, or the shared one when it is
/// on Follow. A layer whose mode a loaded program owns keeps the program's.
fn sync_synth_layer_modes(
    idx: &ParamIndex,
    modern: &mut nord_gui::modern_ui::ModernUiState,
    s: &mut Stage4PanelState,
) {
    for (layer, id) in [(1, "synth_b_osc_mode"), (2, "synth_c_osc_mode")] {
        let Some(own) = idx.value(id) else { continue };
        let shown = match own.round() as i32 {
            0 => idx.shown("synth_osc_mode"),
            _ => idx.shown(id).map(|v| v - 1.0),
        };
        if let Some(v) = shown {
            let mode = osc_mode(v.round() as i32);
            modern.synth_view[layer - 1].osc_mode = mode;
            s.synth_ui.layers[layer].set_osc_mode(mode);
        }
    }
}

#[cfg(test)]
mod modern_sync_tests {
    use super::*;
    use crate::params::Stage4Params;
    use crate::program_hold::Group;
    use nih_plug::prelude::{IntParam, IntRange};
    use nord_core::synth::SynthOscMode;

    #[test]
    fn synth_b_and_c_views_follow_their_mode_parameters() {
        let int = |v, max| IntParam::new("t", v, IntRange::Linear { min: 0, max });
        let p = std::sync::Arc::new(Stage4Params {
            synth_osc_mode: int(2, 3),
            synth_b_osc_mode: int(4, 4),
            ..Stage4Params::default()
        });
        p.program_hold.bind(&p);
        let idx = ParamIndex::new(&*p).with_program_hold(std::sync::Arc::clone(&p));
        let mut modern = nord_gui::modern_ui::ModernUiState::new(true);
        let mut s = Stage4PanelState::default();
        let views = |m: &nord_gui::modern_ui::ModernUiState| m.synth_view.map(|v| v.osc_mode);

        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(views(&modern), [SynthOscMode::Sample, SynthOscMode::Fm]);
        assert_eq!(s.synth_ui.layers[1].osc_mode(), SynthOscMode::Sample);
        assert_eq!(s.synth_ui.layers[2].osc_mode(), SynthOscMode::Fm);

        p.program_hold.hold(Group::PROGRAM);
        modern.synth_view[0].osc_mode = SynthOscMode::Wavetable;
        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(views(&modern)[0], SynthOscMode::Wavetable, "the program's");
        idx.arm("synth_b_osc_mode");
        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(views(&modern)[0], SynthOscMode::Sample);
    }

    fn knobs(v: &nord_gui::modern_ui::synth_view::SynthView) -> [f32; 6] {
        [v.cutoff, v.resonance, v.drive, v.attack, v.decay, v.release]
    }

    #[test]
    fn synth_b_and_c_show_the_shared_filter_and_envelope() {
        let p = std::sync::Arc::new(Stage4Params::default());
        p.program_hold.bind(&p);
        let idx = ParamIndex::new(&*p).with_program_hold(std::sync::Arc::clone(&p));
        let mut modern = nord_gui::modern_ui::ModernUiState::new(true);
        let mut s = Stage4PanelState::default();
        let shared = [
            "synth_filter_cutoff",
            "synth_filter_resonance",
            "synth_filter_drive",
            "synth_attack",
            "synth_decay",
            "synth_release",
        ]
        .map(|id| idx.plain(id).unwrap());

        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(knobs(&modern.synth_view[0]), shared, "B");
        assert_eq!(knobs(&modern.synth_view[1]), shared, "C");

        // A loaded program owns the Synth group: B and C keep the program's values.
        p.program_hold.hold(Group::PROGRAM);
        modern.synth_view[0].cutoff = 500.0;
        modern.synth_view[1].release = 1.5;
        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(modern.synth_view[0].cutoff, 500.0);
        assert_eq!(modern.synth_view[1].release, 1.5);

        // An edit hands only that control to the host (TD-21): the engine writes the shared
        // cutoff to every layer, and the rest stays the program's.
        idx.arm("synth_filter_cutoff");
        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(modern.synth_view[0].cutoff, shared[0]);
        assert_eq!(modern.synth_view[1].cutoff, shared[0]);
        assert_eq!(modern.synth_view[1].release, 1.5);
    }

    #[test]
    fn modern_only_controls_follow_the_host_defaults() {
        let p = Stage4Params::default();
        let idx = ParamIndex::new(&p);
        let mut modern = nord_gui::modern_ui::ModernUiState::new(true);
        let mut s = Stage4PanelState::default();
        modern.transpose = 4;
        modern.scene_ii = true;
        s.split_active = true;
        sync_modern_from_params(&idx, &mut modern, &mut s);
        assert_eq!(modern.transpose, 0);
        assert!(!modern.scene_ii);
        assert!(!s.split_active);
    }
}
