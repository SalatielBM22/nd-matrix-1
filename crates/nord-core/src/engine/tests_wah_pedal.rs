//! Issue #929: the PED variation of the Mod 1 Wah follows the Control Pedal (CC 11 and the
//! Triple Pedal "Control" function), the program load turns PED on for `kFx1Type` 9, and a user
//! edit of the Mod 1 type hands the chain back from the loaded program's firmware words.

use super::*;
use crate::fx::Mod1Type;
use crate::midi::MidiEvent;

/// Program with a Wah of raw type `raw` in the Synth A FX chain.
fn program(raw: u8) -> crate::cbin::ProgramDecoded {
    let mut prog = crate::cbin::ProgramDecoded::default();
    let fx = &mut prog.synth.fx_a;
    fx.mod1_enabled = true;
    fx.mod1_type_raw = raw;
    fx.mod1_rate = 0.5;
    fx.mod1_amount = 1.0;
    prog
}

fn wah_chain(e: &Stage4Engine) -> &LayerFxChain {
    e.fx_chains
        .iter()
        .find(|c| c.mod1_type == Mod1Type::Wah)
        .expect("the wah chain")
}

fn cc11(e: &mut Stage4Engine, value: u8) {
    e.handle_midi(MidiEvent::ControlChange {
        channel: 0,
        controller: crate::midi::cc::CONTROL_PEDAL,
        value,
    });
}

#[test]
fn the_program_load_turns_ped_on_for_the_pedal_variation_only() {
    for (raw, ped) in [(8, false), (9, true), (6, false)] {
        let mut e = Stage4Engine::new(48_000.0);
        e.apply_program(&program(raw));
        assert_eq!(wah_chain(&e).mod1_ped, ped, "kFx1Type {raw}");
    }
}

#[test]
fn cc11_moves_the_ped_wah_position_and_a_lfo_wah_ignores_it() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(9));
    cc11(&mut e, 127);
    assert_eq!(wah_chain(&e).mod1_ped_pos, 1.0);
    cc11(&mut e, 0);
    assert_eq!(wah_chain(&e).mod1_ped_pos, 0.0);

    let mut lfo = Stage4Engine::new(48_000.0);
    lfo.apply_program(&program(8));
    let before = wah_chain(&lfo).mod1_ped_pos;
    cc11(&mut lfo, 127);
    assert_eq!(wah_chain(&lfo).mod1_ped_pos, before);
}

#[test]
fn a_pedal_position_set_before_the_load_is_applied_by_the_load() {
    let mut e = Stage4Engine::new(48_000.0);
    cc11(&mut e, 127);
    e.apply_program(&program(9));
    assert_eq!(wah_chain(&e).mod1_ped_pos, 1.0);
}

#[test]
fn the_ped_wah_output_follows_cc11_through_the_engine() {
    let render = |value: u8| {
        let mut e = Stage4Engine::new(48_000.0);
        e.apply_program(&program(9));
        cc11(&mut e, value);
        (0..4_000)
            .map(|i| {
                let x = ((i * 7919) % 2001) as f32 / 1000.0 - 1.0;
                wah_chain_mut(&mut e).process_frame_with_bpm([x, x], 120.0)
            })
            .collect::<Vec<_>>()
    };
    assert_ne!(render(0), render(127), "CC 11 does not move the wah");
}

fn wah_chain_mut(e: &mut Stage4Engine) -> &mut LayerFxChain {
    e.fx_chains
        .iter_mut()
        .find(|c| c.mod1_type == Mod1Type::Wah)
        .expect("the wah chain")
}

#[test]
fn clearing_the_mod1_words_hands_the_chain_to_the_engine_models() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(9));
    let fx = wah_chain_mut(&mut e);
    assert!(fx.mod1_type_raw.is_some() && fx.mod1_rate_raw.is_some());
    fx.clear_mod1_firmware_words();
    assert!(fx.mod1_type_raw.is_none() && fx.mod1_rate_raw.is_none());
}

#[test]
fn the_triple_pedal_control_function_also_moves_the_ped_wah() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(9));
    e.set_control_pedal(0.25);
    assert_eq!(wah_chain(&e).mod1_ped_pos, 0.25);
}

#[test]
fn the_ctrl_pedal_indicator_follows_cc11_on_the_global_channel_only() {
    let mut e = Stage4Engine::new(48_000.0);
    cc11(&mut e, 127);
    assert_eq!(e.telemetry().morph[1], 1.0);
    // Issue #929 (c): a CC 11 on another MIDI channel (a Logic track set to channel 2) is not the
    // Control Pedal of the instrument; the plugin has no Global channel parameter yet.
    e.handle_midi(MidiEvent::ControlChange {
        channel: 1,
        controller: crate::midi::cc::CONTROL_PEDAL,
        value: 0,
    });
    assert_eq!(e.telemetry().morph[1], 1.0);
}

#[test]
fn the_triple_pedal_control_path_moves_the_ped_wah() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(9));
    e.pedals
        .triple
        .set_func(TripleUnit::Tp2, TriplePedal::Left, TripleFunc::Control);
    e.triple_pedal(TripleUnit::Tp2, TriplePedal::Left, 127);
    assert_eq!(wah_chain(&e).mod1_ped_pos, 1.0);
}

#[test]
fn a_section_load_leaves_the_ped_position_of_the_other_chains_alone() {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(&program(9));
    wah_chain_mut(&mut e).mod1_ped_pos = 0.9;
    e.apply_piano_section(&crate::cbin::PianoPresetDecoded::default());
    assert_eq!(wah_chain(&e).mod1_ped_pos, 0.9);
}

#[test]
fn a_single_layer_load_puts_a_new_ped_wah_at_the_pedal_position() {
    let mut e = Stage4Engine::new(48_000.0);
    cc11(&mut e, 127);
    let prog = program(9);
    let single = prog.synth.clone();
    let preset = crate::cbin::SectionPreset::Synth(Box::new(single));
    e.load_section_preset(&preset, Some(crate::morph::LayerId::SynthB));
    assert_eq!(e.fx_chains[5].mod1_ped_pos, 1.0);
}
