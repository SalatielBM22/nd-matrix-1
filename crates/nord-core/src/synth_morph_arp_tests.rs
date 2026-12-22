//! Arpeggiator Range morph slot (`kArpRange`): decode, the `--synth-arp-range-law` gate, the
//! firmware rounding (ARM run, `docs/research/morph-census.md` s6), release and live edits.

use crate::cbin::{MorphDeltas, SynthLayerDecoded, SynthPresetDecoded};
use crate::engine::Stage4Engine;
use crate::morph::MorphControllers;
use crate::synth::{ArpMode, SynthLayer};
use crate::synth_morph::{SynthMorphSet, ARP_RANGE_SLOT};

/// A layer with Range `base` and a wheel depth of `depth` raw steps.
fn layer(base: u8, depth: i32) -> SynthLayerDecoded {
    let mut dec = SynthLayerDecoded::default();
    dec.arp.range = base;
    dec.arp_range_morph = MorphDeltas {
        wheel: depth as f32 / 127.0,
        ..MorphDeltas::default()
    };
    dec
}

fn wheel(w: f32) -> MorphControllers {
    MorphControllers {
        mod_wheel: w,
        ..MorphControllers::default()
    }
}

/// The set and the layer as a program load leaves them, with the range law on.
fn loaded(base: u8, depth: i32) -> (SynthMorphSet, SynthLayer) {
    let dec = layer(base, depth);
    let mut synth = SynthLayer::new(48_000.0);
    crate::synth_params_arp::apply_arp_modes(&mut synth, &dec);
    synth.arp_range_law = true;
    (SynthMorphSet::from_decoded(&dec), synth)
}

#[test]
fn the_range_depths_survive_a_preset_round_trip() {
    let mut preset = SynthPresetDecoded::default();
    preset.layer_a = layer(7, 22);
    preset.layer_c.arp_range_morph.aftertouch = -5.0 / 127.0;
    let again = SynthPresetDecoded::unpack(&preset.pack().unwrap()).unwrap();
    assert_eq!(again.layer_a.arp.range, 7);
    assert_eq!(
        again.layer_a.arp_range_morph,
        preset.layer_a.arp_range_morph
    );
    assert_eq!(
        again.layer_c.arp_range_morph,
        preset.layer_c.arp_range_morph
    );
    assert_eq!(again.layer_b.arp_range_morph, MorphDeltas::default());
}

#[test]
fn the_wheel_moves_the_range_only_under_the_range_law() {
    let (mut set, mut synth) = loaded(7, 22);
    synth.arp_range_law = false;
    set.apply(&wheel(1.0), &mut synth);
    assert_eq!(synth.arp_range_morphed, None);

    synth.arp_range_law = true;
    set.apply(&wheel(1.0), &mut synth);
    assert_eq!(synth.arp_range_morphed, Some(29));
    set.apply(&wheel(0.0), &mut synth);
    assert_eq!(synth.arp_range_morphed, Some(7));
}

#[test]
fn a_fraction_rounds_to_the_nearest_step_half_up() {
    for (w, raw) in [(0.25, 7), (0.5, 8), (0.75, 8)] {
        let (mut set, mut synth) = loaded(7, 1);
        set.apply(&wheel(w), &mut synth);
        assert_eq!(synth.arp_range_morphed, Some(raw), "wheel {w}");
    }
}

#[test]
fn the_panel_keeps_the_base_while_the_walk_plays_the_morph() {
    let (mut set, mut synth) = loaded(0, 127);
    set.apply(&wheel(1.0), &mut synth);
    assert_eq!(synth.arp_range_morphed, Some(127));
    assert_eq!(
        (synth.arp_range_raw, synth.arp_octave_range),
        (0, 1),
        "a saved program must see the base"
    );
}

#[test]
fn a_live_range_edit_becomes_the_new_base() {
    let (mut set, mut synth) = loaded(0, 1);
    set.apply(&wheel(0.0), &mut synth);
    synth.arp_octave_range = 4; // the panel: three octaves more
    synth.perf.range_extra_thirds = 0;
    set.apply(&wheel(1.0), &mut synth);
    // the ARM detent of three octaves more is raw 96
    assert_eq!(synth.arp_range_morphed, Some(97));
    assert_eq!(synth.arp_octave_range, 4);
}

#[test]
fn gate_mode_and_a_cleared_depth_leave_the_panel_value() {
    let (mut set, mut synth) = loaded(7, 22);
    synth.arp_mode = ArpMode::Gate;
    set.apply(&wheel(1.0), &mut synth);
    assert_eq!(synth.arp_range_morphed, None);

    synth.arp_mode = ArpMode::Up;
    set.apply(&wheel(1.0), &mut synth);
    set.slot_mut(ARP_RANGE_SLOT).delta_wheel = 0.0;
    set.apply(&wheel(1.0), &mut synth);
    assert_eq!(synth.arp_range_morphed, None);
}

#[test]
fn the_engine_plays_the_range_morph_and_drops_it_without_the_firmware_morph() {
    let mut e = Stage4Engine::new(48_000.0);
    let (set, mut synth) = loaded(7, 22);
    synth.arp_mode = ArpMode::Up;
    *e.synth_a = synth;
    e.synth_morph[0] = set;
    e.morph_controllers.mod_wheel = 1.0;
    e.render_frame();
    assert_eq!(e.synth_a.arp_range_morphed, Some(29));
    e.firmware_morph = false;
    e.render_frame();
    assert_eq!(e.synth_a.arp_range_morphed, None);
}
