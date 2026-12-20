//! Extern layer MIDI output tests.

use super::extern_out::*;
use super::*;

fn engine() -> Stage4Engine {
    let mut e = Stage4Engine::new(48_000.0);
    e.extern_out.layers[0].enabled = true;
    e
}

fn drain(e: &mut Stage4Engine) -> Vec<MidiOut> {
    std::iter::from_fn(|| e.pop_midi_out()).collect()
}

fn note(e: &mut Stage4Engine, on: bool, n: u8) {
    e.handle_midi(if on {
        MidiEvent::NoteOn {
            channel: 0,
            note: n,
            velocity: 90,
        }
    } else {
        MidiEvent::NoteOff {
            channel: 0,
            note: n,
            velocity: 0,
        }
    });
}

#[test]
fn extern_layer_emits_transposed_notes_and_is_silent() {
    let mut e = engine();
    e.extern_out.layers[0].octave_shift = 1;
    note(&mut e, true, 60);
    e.extern_out.layers[0].octave_shift = -2;
    note(&mut e, false, 60);
    let out = drain(&mut e);
    assert_eq!(out[0], MidiOut::note_on(12, 72, 90));
    assert_eq!(
        out[1],
        MidiOut::note_off(12, 72),
        "off matches the sent note"
    );
    assert_eq!(out.len(), 2);
    note(&mut e, true, 62);
    assert!((0..256).all(|_| e.synth_a.render_frame() == [0.0, 0.0]));
}

#[test]
fn extern_notes_respect_zones_and_range() {
    let mut e = engine();
    e.split_router.splits[0].enabled = true;
    e.split_router.splits[0].midi_note = 60;
    e.split_router.layer_zone_masks[LayerId::SynthA as usize] = 0b0010;
    note(&mut e, true, 40);
    assert!(
        drain(&mut e).is_empty(),
        "note below the split is outside the zone"
    );
    note(&mut e, true, 72);
    assert_eq!(drain(&mut e).len(), 1);
    e.extern_out.layers[0].octave_shift = 4;
    note(&mut e, true, 90);
    assert!(drain(&mut e).is_empty(), "transposed past 127 is dropped");
}

#[test]
fn cc_program_and_send_on_load() {
    let mut e = engine();
    e.extern_out.layers[0].cc_numbers = [74, 71];
    e.extern_set_cc_value(0, 1, 99);
    assert_eq!(drain(&mut e), vec![MidiOut::control_change(12, 71, 99)]);
    e.extern_set_program(0, 7);
    assert_eq!(
        drain(&mut e),
        vec![MidiOut::program_change(12, 7)],
        "Bank Select is Off by default (manual p.64)"
    );
    e.extern_out.layers[0].bank_msb = Some(1);
    e.extern_out.layers[0].bank_lsb = Some(0);
    e.extern_set_program(0, 7);
    assert_eq!(
        drain(&mut e),
        vec![
            MidiOut::control_change(12, 0, 1),
            MidiOut::control_change(12, 32, 0),
            MidiOut::program_change(12, 7)
        ]
    );
    e.extern_out.layers[0].bank_msb = None;
    e.extern_set_program(0, 8);
    assert_eq!(
        drain(&mut e),
        vec![
            MidiOut::control_change(12, 32, 0),
            MidiOut::program_change(12, 8)
        ],
        "each of MSB and LSB can be Off alone"
    );
    e.extern_send_on_load();
    assert!(drain(&mut e).is_empty(), "Send On Load is off by default");
    e.extern_out.layers[0].send_on_load = true;
    e.extern_send_on_load();
    let out = drain(&mut e);
    assert_eq!(out.len(), 2 + 2 + 1, "LSB, PC, two CC values, volume");
    assert_eq!(out[4], MidiOut::control_change(12, 7, 102));
}

#[test]
fn fader_sends_volume_cc7_on_change_only() {
    let mut e = engine();
    e.extern_sync_volume();
    assert!(drain(&mut e).is_empty());
    e.layer_levels[LayerId::SynthA as usize].base = 0.5;
    e.extern_sync_volume();
    e.extern_sync_volume();
    assert_eq!(drain(&mut e), vec![MidiOut::control_change(12, 7, 64)]);
}

#[test]
fn sustain_and_bend_forward_only_with_the_layer_flags() {
    let mut e = engine();
    e.handle_midi(MidiEvent::ControlChange {
        channel: 0,
        controller: cc::SUSTAIN_PEDAL,
        value: 127,
    });
    e.pedals.pstick[LayerId::SynthA as usize] = false;
    e.refresh_pedal_routing();
    e.handle_midi(MidiEvent::PitchBend {
        channel: 0,
        value: 16383,
    });
    assert!(drain(&mut e).is_empty(), "SUSTPED / PSTICK are off");
    e.pedals.sustped[LayerId::SynthA as usize] = true;
    e.pedals.pstick[LayerId::SynthA as usize] = true;
    e.refresh_pedal_routing();
    assert_eq!(
        drain(&mut e),
        vec![
            MidiOut::control_change(12, 64, 127),
            MidiOut::pitch_bend(12, 16383)
        ]
    );
    e.refresh_pedal_routing();
    assert!(drain(&mut e).is_empty(), "no repeat while unchanged");
}

#[test]
fn disabled_extern_or_off_channel_is_quiet() {
    let mut e = Stage4Engine::new(48_000.0);
    note(&mut e, true, 60);
    assert!(drain(&mut e).is_empty());
    e.extern_out.layers[1].enabled = true;
    e.extern_out.layers[1].channel = None;
    e.layer_midi_channels[LayerId::SynthB as usize] = Some(3);
    e.scene.scene_1_mask |= 1 << LayerId::SynthB as u8;
    e.handle_midi(MidiEvent::NoteOn {
        channel: 3,
        note: 50,
        velocity: 80,
    });
    assert!(drain(&mut e).is_empty());
    e.extern_all_notes_off(1);
}

#[test]
fn extern_note_off_matches_sent_pitch_after_transpose_changes() {
    let mut e = engine();
    e.set_transpose(2);
    e.extern_out.layers[0].octave_shift = 1;
    note(&mut e, true, 60);
    e.set_transpose(-3);
    note(&mut e, false, 60);
    let out = drain(&mut e);
    assert_eq!(
        out[0],
        MidiOut::note_on(12, 74, 90),
        "transpose then octave shift"
    );
    assert_eq!(out[1], MidiOut::note_off(12, 74));
}

#[test]
fn set_layer_extern_switches_audio_for_midi_out_and_back() {
    let mut e = Stage4Engine::new(48_000.0);
    e.set_layer_extern(0, true);
    assert!(e.extern_out.layers[0].enabled);
    note(&mut e, true, 60);
    assert_eq!(drain(&mut e), vec![MidiOut::note_on(12, 60, 90)]);
    assert!((0..256).all(|_| e.synth_a.render_frame() == [0.0, 0.0]));
    // Leaving Extern releases the note that is still sounding on the external gear.
    e.set_layer_extern(0, false);
    assert_eq!(drain(&mut e), vec![MidiOut::note_off(12, 60)]);
    assert!(!e.extern_out.layers[0].enabled);
    note(&mut e, true, 61);
    assert!(drain(&mut e).is_empty(), "back to internal sound");
}

#[test]
fn set_layer_extern_ignores_bad_layers_and_repeats() {
    let mut e = Stage4Engine::new(48_000.0);
    e.set_layer_extern(3, true);
    e.set_layer_extern(1, true);
    e.set_layer_extern(1, true);
    assert!(!e.extern_out.layers[0].enabled && e.extern_out.layers[1].enabled);
    assert!(!e.extern_out.layers[2].enabled);
}

#[test]
fn loading_a_program_sends_extern_on_load() {
    let mut e = engine();
    e.extern_out.layers[0].program = 4;
    e.apply_program(&crate::cbin::ProgramDecoded::default());
    assert!(drain(&mut e).is_empty(), "Send On Load is off by default");
    e.extern_out.layers[0].send_on_load = true;
    e.apply_program(&crate::cbin::ProgramDecoded::default());
    let out = drain(&mut e);
    assert!(
        out.contains(&MidiOut::program_change(12, 4)),
        "program load transmits the stored Program Change: {out:?}"
    );
}

#[test]
fn panic_releases_extern_notes_and_forgets_the_sent_pitch() {
    let mut e = engine();
    note(&mut e, true, 60);
    assert_eq!(drain(&mut e), vec![MidiOut::note_on(12, 60, 90)]);
    e.panic();
    assert_eq!(drain(&mut e), vec![MidiOut::note_off(12, 60)]);
    // The pitch was forgotten: a later release sends nothing.
    note(&mut e, false, 60);
    assert!(drain(&mut e).is_empty());
}

#[test]
fn panic_releases_keyboard_notes_sent_on_the_global_channel() {
    let mut e = Stage4Engine::new(48_000.0);
    e.handle_keyboard_midi(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 80,
    });
    assert_eq!(drain(&mut e).len(), 1);
    e.panic();
    assert_eq!(drain(&mut e), vec![MidiOut::note_off(0, 64)]);
    e.handle_keyboard_midi(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
        velocity: 0,
    });
    assert!(drain(&mut e).is_empty(), "no stale pairing after PANIC");
}

#[test]
fn panic_with_every_note_down_on_all_outputs_loses_no_note_off() {
    let mut e = Stage4Engine::new(48_000.0);
    for (i, layer) in e.extern_out.layers.iter_mut().enumerate() {
        layer.enabled = true;
        layer.channel = Some(i as u8 + 1);
    }
    for n in 0..128u8 {
        e.handle_keyboard_midi(MidiEvent::NoteOn {
            channel: 0,
            note: n,
            velocity: 80,
        });
        for i in 0..3 {
            e.extern_note_on(i, n, 90);
        }
        drain(&mut e);
    }
    e.panic();
    let off = drain(&mut e).len();
    assert_eq!(off, 4 * 128, "three Extern layers and the keyboard");
    assert_eq!(e.extern_out.queue.dropped(), 0);
}

#[test]
fn a_preset_section_load_sends_nothing_to_extern() {
    let mut e = engine();
    e.extern_out.layers[0].send_on_load = true;
    e.extern_out.layers[0].channel = Some(5);
    e.apply_piano_section(&crate::cbin::ProgramDecoded::default().piano);
    assert!(drain(&mut e).is_empty(), "only a program load sends");
}
