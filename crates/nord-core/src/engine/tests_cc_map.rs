//! Incoming CC map of manual Appendix II (p.68-70) and the Volume Dev CC (p.62).
//! Spec: `docs/specs/midi-and-control.md` section 3.

use super::*;

fn cc_in(e: &mut Stage4Engine, controller: u8, value: u8) {
    e.handle_midi(MidiEvent::ControlChange {
        channel: 0,
        controller,
        value,
    });
}

#[test]
fn filter_freq_is_cc59_and_resonance_cc60() {
    let mut e = Stage4Engine::new(48_000.0);
    cc_in(&mut e, cc::SYNTH_FILTER_CUTOFF, 127);
    assert!(e.synth_cutoff_morph.iter().all(|m| m.base == 1.0));
    assert!(e.synth_morph.iter().all(|m| m.resonance.base != 1.0));
    cc_in(&mut e, cc::SYNTH_FILTER_RESONANCE, 127);
    assert!(e.synth_morph.iter().all(|m| m.resonance.base == 1.0));
    // The old numbers act no more: CC60 used to be the cutoff.
    cc_in(&mut e, 60, 0);
    assert!(e.synth_cutoff_morph.iter().all(|m| m.base == 1.0));
}

#[test]
fn rotary_speed_is_cc108_and_cc82_is_not() {
    let mut e = Stage4Engine::new(48_000.0);
    cc_in(&mut e, 82, 127);
    assert_eq!(e.organ_a.rotary_speed, RotarySpeed::Slow);
    cc_in(&mut e, cc::ROTARY_SPEED, 127);
    assert_eq!(e.organ_a.rotary_speed, RotarySpeed::Fast);
    assert_eq!(e.organ_b.rotary_speed, RotarySpeed::Fast);
}

#[test]
fn layer_scene_is_cc8_and_cc85_is_mod1_amount() {
    let mut e = Stage4Engine::new(48_000.0);
    cc_in(&mut e, cc::MOD1_AMOUNT, 127);
    assert!(!e.scene.scene_2_active, "CC85 no longer switches the scene");
    assert!(e.fx_chains.iter().all(|c| c.mod1_amount == 1.0));
    cc_in(&mut e, cc::LAYER_SCENE, 127);
    assert!(e.scene.scene_2_active);
    cc_in(&mut e, cc::LAYER_SCENE, 0);
    assert!(!e.scene.scene_2_active);
}

#[test]
fn compressor_is_cc117_and_cc115_is_a_focus_number() {
    let mut e = Stage4Engine::new(48_000.0);
    let before = e.master_bus.compressor_amount;
    cc_in(&mut e, cc::SYNTH_FOCUS_SCENE_1, 127);
    cc_in(&mut e, cc::ORGAN_FOCUS_SCENE_1, 127);
    assert_eq!(e.master_bus.compressor_amount, before);
    cc_in(&mut e, cc::MASTER_COMPRESSOR, 127);
    assert_eq!(e.master_bus.compressor_amount, 1.0);
}

#[test]
fn volume_cc7_is_received_as_a_dev_cc() {
    let mut e = Stage4Engine::new(48_000.0);
    cc_in(&mut e, cc::VOLUME, 64);
    assert!((e.pedals.volume_gain() - 64.0 / 127.0).abs() < 1e-6);
    e.midi_menu.dev = MidiMode::Send;
    cc_in(&mut e, cc::VOLUME, 127);
    assert!(
        (e.pedals.volume_gain() - 64.0 / 127.0).abs() < 1e-6,
        "Dev receive off drops Volume"
    );
    e.midi_menu.dev = MidiMode::Receive;
    e.midi_menu.ctrl = MidiMode::Off;
    cc_in(&mut e, cc::VOLUME, 127);
    assert_eq!(e.pedals.volume_gain(), 1.0, "Ctrl off does not matter");
}

#[test]
fn volume_cc7_is_sent_with_the_dev_group() {
    let mut e = Stage4Engine::new(48_000.0);
    e.midi_menu.dev = MidiMode::Off;
    e.midi_menu.ctrl = MidiMode::SendReceive;
    e.handle_keyboard_midi(MidiEvent::ControlChange {
        channel: 0,
        controller: cc::VOLUME,
        value: 9,
    });
    assert!(e.pop_midi_out().is_none(), "Dev send off blocks CC7");
}
