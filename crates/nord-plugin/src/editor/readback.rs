//! Read-back: copy the current host parameter values into the panel state so knobs, faders,
//! drawbars and LEDs show host automation and presets.
//!
//! GUI thread only; reads go through `ParamPtr::unmodulated_plain_value`, which is an atomic
//! load, so no lock is taken and the audio thread is never involved.
//!
//! Scope: the top-level `Stage4PanelState` fields that the sink also writes (levels, layer
//! enables, organ model/drawbars/percussion/rotary, piano selectors, global synth filter and
//! envelope, mod wheel) and the FX knobs of the focused slot. Per-layer synth/organ detail kept
//! in `ui_state` is panel-local and not mirrored yet (tracked in the editor spec).

use super::index::ParamIndex;
use super::map::DRAWBARS_A;
use nord_core::fx::{Mod1Type, Mod2Type, ReverbModel};
use nord_core::organ::{OrganModel, RotarySpeed};
use nord_core::piano::{PianoCategory, PianoTimbre, VelocityTouch};
use nord_core::synth::SynthOscMode;
use nord_gui::panel::Stage4PanelState;

fn organ_model(i: i32) -> OrganModel {
    match i {
        1 => OrganModel::Vox,
        2 => OrganModel::Farfisa,
        3 => OrganModel::Pipe1,
        4 => OrganModel::Pipe2,
        _ => OrganModel::B3,
    }
}

fn piano_category(i: i32) -> PianoCategory {
    match i {
        1 => PianoCategory::Upright,
        2 => PianoCategory::Electric,
        3 => PianoCategory::Clav,
        4 => PianoCategory::Digital,
        5 => PianoCategory::Misc,
        _ => PianoCategory::Grand,
    }
}

fn piano_timbre(i: i32) -> PianoTimbre {
    match i {
        0 => PianoTimbre::Soft,
        2 => PianoTimbre::Bright,
        3 => PianoTimbre::Dyno1,
        4 => PianoTimbre::Dyno2,
        _ => PianoTimbre::Mid,
    }
}

fn piano_touch(i: i32) -> VelocityTouch {
    match i {
        1 => VelocityTouch::Light,
        2 => VelocityTouch::Heavy,
        _ => VelocityTouch::Medium,
    }
}

fn osc_mode(i: i32) -> SynthOscMode {
    match i {
        1 => SynthOscMode::Wavetable,
        2 => SynthOscMode::Fm,
        3 => SynthOscMode::Sample,
        _ => SynthOscMode::Analog,
    }
}

/// Overwrite `state` fields from the host parameters (missing parameters are skipped).
pub fn sync_panel_from_params(idx: &ParamIndex, s: &mut Stage4PanelState) {
    let f = |id: &str| idx.shown(id);
    let b = |id: &str| idx.shown(id).map(|v| v >= 0.5);
    let i = |id: &str| idx.shown(id).map(|v| v.round() as i32);

    if let Some(v) = f("master_level") {
        s.master_volume = v;
    }
    if let Some(v) = f("mod_wheel") {
        s.mod_wheel = v;
    }
    if let Some(v) = f("master_compressor") {
        s.master_comp = v;
    }
    if let Some(fast) = b("rotary_speed_fast") {
        s.rotary_speed = if fast {
            RotarySpeed::Fast
        } else if s.rotary_stop {
            RotarySpeed::Stop
        } else {
            RotarySpeed::Slow
        };
    }
    if let Some(v) = f("rotary_drive") {
        s.rotary_drive = v;
    }
    if let Some(v) = b("organx_stop_mode") {
        s.rotary_stop = v;
    }

    // Layer enables and levels.
    for (flag, id) in [
        (&mut s.organ_a_active, "organ_a_enabled"),
        (&mut s.organ_b_active, "organ_b_enabled"),
        (&mut s.piano_a_active, "piano_a_enabled"),
        (&mut s.piano_b_active, "piano_b_enabled"),
        (&mut s.synth_a_active, "synth_a_enabled"),
        (&mut s.synth_b_active, "synth_b_enabled"),
        (&mut s.synth_c_active, "synth_c_enabled"),
    ] {
        if let Some(v) = b(id) {
            *flag = v;
        }
    }
    for (lvl, id) in [
        (&mut s.organ_a_level, "organ_a_level"),
        (&mut s.organ_b_level, "organ_b_level"),
        (&mut s.piano_a_level, "piano_a_level"),
        (&mut s.piano_b_level, "piano_b_level"),
        (&mut s.synth_a_level, "synth_a_level"),
        (&mut s.synth_b_level, "synth_b_level"),
        (&mut s.synth_c_level, "synth_c_level"),
    ] {
        if let Some(v) = f(id) {
            *lvl = v;
        }
    }

    // Organ.
    if let Some(v) = i("organ_model") {
        s.organ_model = organ_model(v);
    }
    for (slot, id) in s.organ_drawbars.iter_mut().zip(DRAWBARS_A) {
        if let Some(v) = i(id) {
            *slot = v.clamp(0, 8) as u8;
        }
    }
    for (flag, id) in [
        (&mut s.perc_on, "organ_perc_enable"),
        (&mut s.perc_soft, "organ_perc_soft"),
        (&mut s.perc_fast, "organ_perc_fast"),
        (&mut s.perc_third, "organ_perc_third"),
    ] {
        if let Some(v) = b(id) {
            *flag = v;
        }
    }

    // Piano.
    if let Some(v) = i("piano_category") {
        s.piano_cat = piano_category(v);
    }
    if let Some(v) = i("piano_timbre") {
        s.piano_timbre = piano_timbre(v);
    }
    if let Some(v) = i("piano_touch") {
        s.piano_touch = piano_touch(v);
    }
    if let Some(v) = b("piano_string_res") {
        s.string_res = v;
    }
    if let Some(v) = b("piano_pedal_noise") {
        s.pedal_noise = v;
    }

    // Synth (global filter and envelope).
    if let Some(v) = i("synth_osc_mode") {
        s.synth_osc_mode = osc_mode(v);
    }
    for (slot, id) in [
        (&mut s.synth_cutoff, "synth_filter_cutoff"),
        (&mut s.synth_resonance, "synth_filter_resonance"),
        (&mut s.synth_drive, "synth_filter_drive"),
        (&mut s.synth_attack, "synth_attack"),
        (&mut s.synth_decay, "synth_decay"),
        (&mut s.synth_release, "synth_release"),
    ] {
        if let Some(v) = f(id) {
            *slot = v;
        }
    }
    sync_fx_focus(idx, s);
    super::readback_menu::sync_menu_from_params(idx, &mut s.program_ui.menu);
}

/// Host layer number (`fx_*_{n}`) the modern effects bay's tab addresses (`modern_fx_slot`: its
/// focus values are not classic slots, and Piano follows the Layer B focus).
pub fn fx_focus_layer(focus: usize, piano_b: bool) -> u8 {
    let slot = nord_gui::modern_ui::fx_focus::modern_fx_slot(focus, piano_b);
    (nord_gui::audio::chain_of_slot(usize::from(slot)) + 1) as u8
}

fn sync_fx_focus(idx: &ParamIndex, s: &mut Stage4PanelState) {
    let n = Some(fx_focus_layer(s.fx_focus, s.fx_ui.piano_b));
    let f = |family: &str| idx.shown_of(family, n);
    for (slot, family) in [
        (&mut s.eq_drive, "fx_drive"),
        (&mut s.eq_bass, "fx_eq_bass"),
        (&mut s.eq_mid, "fx_eq_mid"),
        (&mut s.eq_mid_freq, "fxx_eq_mid_freq"),
        (&mut s.eq_treble, "fx_eq_treble"),
        (&mut s.delay_feedback, "fx_delay_fb"),
        (&mut s.delay_mix, "fx_delay_mix"),
        (&mut s.reverb_mix, "fx_rev_mix"),
        (&mut s.mod1_rate, "fxsel_mod1_rate"),
        (&mut s.mod1_amount, "fxx_mod1_amount"),
        (&mut s.mod2_rate, "fxsel_mod2_rate"),
        (&mut s.mod2_amount, "fxx_mod2_amount"),
    ] {
        if let Some(v) = f(family) {
            *slot = v;
        }
    }
    if let Some(v) = f("fx_delay_on") {
        s.delay_on = v >= 0.5;
    }
    if let Some(v) = f("fxsel_mod1_type") {
        s.mod1_type = mod1_type(v.round() as i32);
        // Ring Mod shows its own pitch parameter on the RATE knob.
        if s.mod1_type == nord_core::fx::Mod1Type::RingMod {
            if let Some(c) = f("fxsel_mod1_carrier") {
                s.mod1_rate = c;
            }
        }
    }
    if let Some(v) = f("fxsel_mod2_type") {
        s.mod2_type = mod2_type(v.round() as i32);
    }
    if let Some(v) = f("fxsel_rev_model") {
        s.reverb_model = reverb_model(v.round() as i32);
    }
    sync_rack_on(idx, s);
}

/// Rack power (`fxx_rack_on_*`) of the six FX slots: the modern bay's power button and its Glb / Grp tabs
/// show every slot they drive.
fn sync_rack_on(idx: &ParamIndex, s: &mut Stage4PanelState) {
    for (slot, chain) in s.fx_ui.chains.iter_mut().enumerate() {
        let n = (nord_gui::audio::chain_of_slot(slot) + 1) as u8;
        let mut on = idx.shown_of("fxx_rack_on", Some(n)).map(|v| v >= 0.5);
        if slot == 0 {
            // The Organ slot drives both Organ chains (layers 1 and 2): off if either is off.
            let b = idx.shown_of("fxx_rack_on", Some(2)).map(|v| v >= 0.5);
            on = on.zip(b).map(|(a, b)| a && b).or(on);
        }
        if let Some(v) = on {
            chain.rack_on = v;
        }
    }
}

fn mod1_type(i: i32) -> Mod1Type {
    match i {
        1 => Mod1Type::Tremolo,
        2 => Mod1Type::AutoPan,
        3 => Mod1Type::RingMod,
        4 => Mod1Type::Wah,
        5 => Mod1Type::AutoWah,
        6 => Mod1Type::Pump,
        _ => Mod1Type::Off,
    }
}

fn mod2_type(i: i32) -> Mod2Type {
    match i {
        1 => Mod2Type::Chorus,
        2 => Mod2Type::Flanger,
        3 => Mod2Type::Phaser,
        4 => Mod2Type::Vibe,
        5 => Mod2Type::Spin,
        6 => Mod2Type::Ensemble,
        _ => Mod2Type::Off,
    }
}

fn reverb_model(i: i32) -> ReverbModel {
    match i {
        1 => ReverbModel::Booth,
        2 => ReverbModel::Room,
        3 => ReverbModel::Stage,
        4 => ReverbModel::Spring,
        5 => ReverbModel::Hall,
        6 => ReverbModel::Cathedral,
        _ => ReverbModel::Off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::map::enum_index;
    use crate::fx_selectors::{Mod1Sel, Mod2Sel, ReverbModelSel};
    use crate::params::Stage4Params;

    #[test]
    fn defaults_are_read_from_the_host_parameters() {
        let p = Stage4Params::default();
        let idx = ParamIndex::new(&p);
        let mut s = Stage4PanelState {
            master_volume: 0.0,
            organ_drawbars: [0; 9],
            ..Default::default()
        };
        sync_panel_from_params(&idx, &mut s);
        assert!((s.master_volume - 0.8).abs() < 1e-6);
        assert_eq!(s.organ_drawbars, [8, 8, 8, 0, 0, 0, 0, 0, 0]);
        assert_eq!(s.organ_model, OrganModel::B3);
        assert!(s.organ_a_active && !s.organ_b_active);
    }

    #[test]
    fn host_enum_indices_round_trip_through_the_name_matching_mapper() {
        for k in [Mod1Type::Off, Mod1Type::Wah, Mod1Type::Pump] {
            let i = enum_index::<Mod1Sel>(&k).unwrap() as i32;
            assert_eq!(mod1_type(i), k);
        }
        for k in [Mod2Type::Off, Mod2Type::Vibe, Mod2Type::Ensemble] {
            let i = enum_index::<Mod2Sel>(&k).unwrap() as i32;
            assert_eq!(mod2_type(i), k);
        }
        for k in [
            ReverbModel::Off,
            ReverbModel::Spring,
            ReverbModel::Cathedral,
        ] {
            let i = enum_index::<ReverbModelSel>(&k).unwrap() as i32;
            assert_eq!(reverb_model(i), k);
        }
    }

    #[test]
    fn selector_indices_agree_with_the_write_side() {
        use crate::editor::map::{
            organ_model_index, osc_mode_index, piano_category_index, piano_timbre_index,
            piano_touch_index,
        };
        for m in [OrganModel::B3, OrganModel::Pipe2, OrganModel::Farfisa] {
            assert_eq!(organ_model(organ_model_index(m) as i32), m);
        }
        for c in [
            PianoCategory::Grand,
            PianoCategory::Misc,
            PianoCategory::Clav,
        ] {
            assert_eq!(piano_category(piano_category_index(c) as i32), c);
        }
        for t in [PianoTimbre::Soft, PianoTimbre::Dyno2, PianoTimbre::Mid] {
            assert_eq!(piano_timbre(piano_timbre_index(t).unwrap() as i32), t);
        }
        for t in [VelocityTouch::Light, VelocityTouch::Heavy] {
            assert_eq!(piano_touch(piano_touch_index(t) as i32), t);
        }
        for m in [SynthOscMode::Fm, SynthOscMode::Sample] {
            assert_eq!(osc_mode(osc_mode_index(m) as i32), m);
        }
    }

    #[test]
    fn the_rate_knob_shows_the_carrier_while_the_type_is_ring_mod() {
        use crate::fx_selectors::carrier;
        use nih_plug::prelude::EnumParam;
        let mut p = crate::params::Stage4Params::default();
        let mut s = Stage4PanelState {
            fx_focus: 0,
            ..Default::default()
        };
        let want = fx_focus_layer(s.fx_focus, s.fx_ui.piano_b) as usize;
        p.layer_fx_selectors.layers[want - 1].mod1_carrier_hz = carrier("c", 1234.0);
        sync_fx_focus(&ParamIndex::new(&p), &mut s);
        assert!(
            (s.mod1_rate - 4.0).abs() < 1e-3,
            "an LFO type shows the rate"
        );
        p.layer_fx_selectors.layers[want - 1].mod1_type = EnumParam::new("t", Mod1Sel::RingMod);
        sync_fx_focus(&ParamIndex::new(&p), &mut s);
        assert!((s.mod1_rate - 1234.0).abs() < 0.5, "{}", s.mod1_rate);
    }

    #[test]
    fn rack_power_of_every_slot_follows_the_host() {
        let mut p = crate::params::Stage4Params::default();
        let mut s = Stage4PanelState::default();
        s.fx_ui.chains.iter_mut().for_each(|c| c.rack_on = false);
        sync_rack_on(&ParamIndex::new(&p), &mut s);
        assert!(
            s.fx_ui.chains.iter().all(|c| c.rack_on),
            "host default is on"
        );
        // Chains 2 and 4 are the slots 1 (Piano A) and 3 (Synth A).
        for chain in [2, 4] {
            p.layer_fx_extra.layers[chain].rack_on = nih_plug::prelude::BoolParam::new("t", false);
        }
        sync_rack_on(&ParamIndex::new(&p), &mut s);
        let on: Vec<bool> = s.fx_ui.chains.iter().map(|c| c.rack_on).collect();
        assert_eq!(on, [true, false, true, false, true, true]);
    }

    #[test]
    fn organ_rack_is_off_when_either_organ_layer_is_off() {
        let mut p = crate::params::Stage4Params::default();
        p.layer_fx_extra.layers[1].rack_on = nih_plug::prelude::BoolParam::new("t", false);
        let mut s = Stage4PanelState::default();
        sync_rack_on(&ParamIndex::new(&p), &mut s);
        assert!(
            !s.fx_ui.chains[0].rack_on,
            "Organ B off must show the Organ slot off"
        );
    }

    #[test]
    fn fx_focus_uses_the_chain_of_the_slot() {
        assert_eq!(fx_focus_layer(0, false), 1, "Org");
        assert_eq!(fx_focus_layer(1, false), 3, "Pno = Piano A");
        assert_eq!(fx_focus_layer(1, true), 4, "Pno, Layer B");
        assert_eq!(fx_focus_layer(2, false), 5, "Syn = Synth A, not Piano B");
        assert_eq!(fx_focus_layer(5, false), 5, "Grp S");
    }
}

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
