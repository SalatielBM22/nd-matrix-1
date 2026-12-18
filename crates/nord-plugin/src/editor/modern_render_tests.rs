//! Render proof: what the modern effects bay sends changes the piano audio through the host
//! parameters (`map_command` -> params -> `sync_to_engine` -> engine), as in a DAW.
//!
//! The Piano A layer is FX chain 2 (`chain_of_slot(1)`, host layer 3). nih-plug keeps
//! `set_plain_value` crate-private (see `library_off_tests::set_program`), so a host write is
//! applied by replacing the parameter object with one whose value is the written one.

use super::index::ParamIndex;
use super::map::map_command;
use super::write::ParamWrite;
use crate::fx_params::LayerFxParams;
use crate::params::Stage4Params;
use nih_plug::prelude::*;
use nord_core::engine::Stage4Engine;
use nord_core::midi::MidiEvent;
use nord_gui::audio::AudioCommand;

const RATE: f32 = 48_000.0;
/// 0.6 s: longer than the 0.4 s delay, so the first repeat is inside the render.
const FRAMES: usize = 28_800;

fn float(plain: f32, min: f32, max: f32) -> FloatParam {
    FloatParam::new("t", plain, FloatRange::Linear { min, max })
}

/// The host write `w` as the host would have stored it, for the families of `LayerFxParams`.
/// Other families (selectors, `fxx_*`) are not part of this render proof.
fn apply(p: &mut LayerFxParams, w: &ParamWrite) {
    match w.family {
        "fx_drive" => p.drive = float(w.plain, 0.0, 1.0),
        "fx_eq_bass" => p.eq_bass_db = float(w.plain, -16.0, 16.0),
        "fx_eq_mid" => p.eq_mid_db = float(w.plain, -16.0, 16.0),
        "fx_eq_treble" => p.eq_treble_db = float(w.plain, -16.0, 16.0),
        "fx_delay_on" => p.delay_enabled = BoolParam::new("t", w.plain >= 0.5),
        "fx_delay_fb" => p.delay_feedback = float(w.plain, 0.0, 1.0),
        "fx_delay_mix" => p.delay_mix = float(w.plain, 0.0, 1.0),
        "fx_rev_mix" => p.reverb_mix = float(w.plain, 0.0, 1.0),
        _ => {}
    }
}

/// Applies `cmds` as the plugin editor does (mapped writes into host parameters) with only
/// Piano A on, then plays a chord through `sync_to_engine` and returns the stereo output.
fn params_for(cmds: &[AudioCommand]) -> Stage4Params {
    let mut params = Stage4Params {
        organ_a_enabled: BoolParam::new("t", false),
        synth_a_enabled: BoolParam::new("t", false),
        ..Default::default()
    };
    for cmd in cmds {
        let mut writes = Vec::new();
        assert!(map_command(cmd, &mut writes), "{cmd:?} is not mapped");
        assert!(!writes.is_empty(), "{cmd:?} writes nothing");
        let index = ParamIndex::new(&params);
        for w in &writes {
            assert!(
                index.contains(&w.host_id()),
                "no host parameter {}",
                w.host_id()
            );
        }
        // Every addressed layer gets its writes, so a leak between layers would be heard.
        for w in writes.iter().filter(|w| w.family == "fxx_rack_on") {
            if let Some(n) = w.layer.filter(|n| (1..=7).contains(n)) {
                params.layer_fx_extra.layers[usize::from(n) - 1].rack_on =
                    BoolParam::new("t", w.plain >= 0.5);
            }
        }
        for w in writes.iter().filter(|w| w.family.starts_with("fx_")) {
            if let Some(n) = w.layer.filter(|n| (1..=7).contains(n)) {
                apply(&mut params.layer_fx.layers[usize::from(n) - 1], w);
            }
        }
    }
    params
}

fn play_chord(engine: &mut Stage4Engine) {
    for note in [48u8, 60, 64, 67] {
        engine.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note,
            velocity: 100,
        });
    }
}

fn render(cmds: &[AudioCommand]) -> Vec<[f32; 2]> {
    let mut engine = Stage4Engine::new(RATE);
    params_for(cmds).sync_to_engine(&mut engine);
    play_chord(&mut engine);
    (0..FRAMES).map(|_| engine.render_frame()).collect()
}

fn max_diff(a: &[[f32; 2]], b: &[[f32; 2]]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x[0] - y[0]).abs().max((x[1] - y[1]).abs()))
        .fold(0.0, f32::max)
}

fn peak(a: &[[f32; 2]]) -> f32 {
    a.iter()
        .map(|x| x[0].abs().max(x[1].abs()))
        .fold(0.0, f32::max)
}

#[test]
fn the_piano_renders_sound_with_default_effects() {
    let dry = render(&[]);
    assert!(peak(&dry) > 1e-3, "baseline is silent: peak {}", peak(&dry));
    assert!(dry.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn delay_mix_and_feedback_from_the_modern_bay_change_the_piano() {
    let dry = render(&[]);
    let wet = render(&[AudioCommand::SetFxDelay {
        enabled: true,
        feedback: 0.6,
        mix: 0.8,
    }]);
    let d = max_diff(&dry, &wet);
    assert!(d > 1e-3, "delay did not change the audio (max diff {d})");
}

#[test]
fn amp_drive_and_eq_change_the_piano() {
    let dry = render(&[]);
    let driven = render(&[AudioCommand::SetFxEq {
        drive: 1.0,
        bass: 12.0,
        mid: 0.0,
        mid_freq: 1000.0,
        treble: -12.0,
    }]);
    let d = max_diff(&dry, &driven);
    assert!(
        d > 1e-3,
        "drive / EQ did not change the audio (max diff {d})"
    );
}

#[test]
fn reverb_mix_changes_the_piano() {
    let dry = render(&[AudioCommand::SetFxReverb {
        model: nord_core::fx::ReverbModel::Hall,
        mix: 0.0,
    }]);
    let wet = render(&[AudioCommand::SetFxReverb {
        model: nord_core::fx::ReverbModel::Hall,
        mix: 1.0,
    }]);
    assert!(max_diff(&dry, &wet) > 1e-3, "Reverb mix had no effect");
}

#[test]
fn a_delay_on_another_slot_leaves_the_piano_alone_and_piano_a_slot_changes_it() {
    use nord_gui::audio::{FxEdit, FxFlag, FxFloat};
    let delay = |slot: u8| {
        [
            AudioCommand::Fx(FxEdit::Flag {
                slot,
                param: FxFlag::DelayEnabled,
                on: true,
            }),
            AudioCommand::Fx(FxEdit::Float {
                slot,
                param: FxFloat::DelayFeedback,
                value: 0.6,
            }),
            AudioCommand::Fx(FxEdit::Float {
                slot,
                param: FxFloat::DelayMix,
                value: 0.8,
            }),
        ]
    };
    let dry = render(&[]);
    // Slot 5 is Synth C (chain 6, host layer 7); slot 1 is Piano A (chain 2, host layer 3).
    assert_eq!(
        max_diff(&dry, &render(&delay(5))),
        0.0,
        "Synth C delay leaked into the piano"
    );
    assert!(
        max_diff(&dry, &render(&delay(1))) > 1e-3,
        "Piano A delay is inaudible"
    );
}

/// The power button of the modern bay: with the rack off the Piano A audio is the dry piano
/// whatever Delay and Reverb are set to, and with the rack on again the effects are back.
#[test]
fn rack_power_bypasses_a_loud_delay_and_reverb_and_back() {
    use nord_gui::audio::{FxEdit, FxFlag};
    let loud = [
        AudioCommand::SetFxDelay {
            enabled: true,
            feedback: 0.7,
            mix: 1.0,
        },
        AudioCommand::SetFxReverb {
            model: nord_core::fx::ReverbModel::Hall,
            mix: 1.0,
        },
    ];
    let power = |on: bool| {
        AudioCommand::Fx(FxEdit::Flag {
            slot: 1,
            param: FxFlag::RackOn,
            on,
        })
    };
    let with = |extra: AudioCommand| {
        let mut v = loud.to_vec();
        v.push(extra);
        v
    };
    let wet = render(&loud);
    let off = render(&with(power(false)));
    let off_only = render(&[power(false)]);
    let back = render(&with(power(true)));
    assert!(max_diff(&wet, &off) > 1e-3, "bypass left the effects on");
    // The first 5 ms still fade (the rack starts wet); compare after the fade.
    let (off, off_only) = (&off[1_000..], &off_only[1_000..]);
    assert_eq!(
        max_diff(off, off_only),
        0.0,
        "a bypassed rack still depends on its Delay / Reverb settings"
    );
    assert_eq!(
        max_diff(&wet, &back),
        0.0,
        "power on again is not the wet render"
    );
    // A rack of another layer (Synth C, host layer 7) leaves the piano alone.
    let other = AudioCommand::Fx(FxEdit::Flag {
        slot: 5,
        param: FxFlag::RackOn,
        on: false,
    });
    assert_eq!(max_diff(&wet, &render(&with(other))), 0.0, "bypass leaked");
}

/// One engine kept alive: power on, off, on again through the host parameters, as a DAW does.
/// While off the audio equals a rack that was off all along (no effect state leaks in); after
/// switching on the Delay and Reverb are back.
#[test]
fn rack_power_toggled_on_a_live_engine_goes_dry_and_comes_back() {
    use nord_gui::audio::{FxEdit, FxFlag};
    let power = |on: bool| {
        AudioCommand::Fx(FxEdit::Flag {
            slot: 1,
            param: FxFlag::RackOn,
            on,
        })
    };
    let loud = [
        AudioCommand::SetFxDelay {
            enabled: true,
            feedback: 0.7,
            mix: 1.0,
        },
        AudioCommand::SetFxReverb {
            model: nord_core::fx::ReverbModel::Hall,
            mix: 1.0,
        },
    ];
    let with_power = |on: bool| {
        let mut v = loud.to_vec();
        v.push(power(on));
        params_for(&v)
    };
    let (on, off) = (with_power(true), with_power(false));
    let seg = |e: &mut Stage4Engine| (0..FRAMES).map(|_| e.render_frame()).collect::<Vec<_>>();

    // Reference: the rack is off from the start; its second segment is the dry piano.
    let mut reference = Stage4Engine::new(RATE);
    off.sync_to_engine(&mut reference);
    play_chord(&mut reference);
    seg(&mut reference);
    let dry = seg(&mut reference);
    let dry_third = seg(&mut reference);

    let mut live = Stage4Engine::new(RATE);
    on.sync_to_engine(&mut live);
    play_chord(&mut live);
    let wet = seg(&mut live);
    off.sync_to_engine(&mut live);
    let bypassed = seg(&mut live);
    on.sync_to_engine(&mut live);
    let back = seg(&mut live);

    assert!(
        max_diff(&wet[1_000..], &dry[1_000..]) > 1e-3,
        "the effects were never audible"
    );
    assert_eq!(
        max_diff(&bypassed[1_000..], &dry[1_000..]),
        0.0,
        "the switched-off rack is not the dry piano"
    );
    assert!(
        max_diff(&back[1_000..], &dry_third[1_000..]) > 1e-3,
        "the effects did not come back"
    );
}
