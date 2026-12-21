//! Sample voice on Synth layers A, B and C: the native engine must treat the three alike.
//!
//! `docs/research/sample-layers-bc-lle-vs-core.md` s2. The LLE routes layer B and C through SY
//! frame words 2..5 (`NS4_LLE_SY_LAYERS=1`); the native core has one `SynthLayer` type and one
//! mix law for all three, so these tests pin that structure. They do not say the native level
//! matches the firmware (that needs local firmware, see the note's measurement plan).

use super::*;
use crate::synth::{SynthOscMode, SynthSampleSound};
use std::sync::Arc;

/// ASSUMED: test fixture, the three synth layers in `LayerId` order; no firmware meaning.
const LAYERS: [LayerId; 3] = [LayerId::SynthA, LayerId::SynthB, LayerId::SynthC];

/// ASSUMED: fixture waveform, a sine at 0.0625 cycles per sample (3 kHz at 48 kHz), 0.5 peak,
/// looped over `480..4320`; chosen so the voice is audible and deterministic, not measured
/// from any firmware sample. Confirm nothing here depends on it: the tests compare layers only.
fn tone() -> Arc<SynthSampleSound> {
    let pcm: Vec<f32> = (0..4800)
        .map(|i| 0.5 * (i as f32 * 0.0625 * std::f32::consts::TAU).sin())
        .collect();
    Arc::new(SynthSampleSound::new_synthetic(
        "tone",
        60,
        &pcm,
        48_000.0,
        Some((480, 4320)),
        0,
    ))
}

/// Main L/R of a held note 60 / velocity 100 with the sample on `layer` only.
fn render(layer: LayerId, level: f32, frames: usize) -> Vec<[f32; 2]> {
    let mut e = Stage4Engine::new(48_000.0);
    e.scene.scene_1_mask = 1 << layer as u8;
    e.layer_levels[layer as usize] = MorphParameter::new(level);
    let synth = match layer {
        LayerId::SynthA => &mut e.synth_a,
        LayerId::SynthB => &mut e.synth_b,
        _ => &mut e.synth_c,
    };
    synth.osc_mode = SynthOscMode::Sample;
    synth.load_sample(Some(tone()));
    e.handle_midi(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    (0..frames)
        .map(|_| {
            let f = e.render_frame_multi();
            [f[0], f[1]]
        })
        .collect()
}

fn energy(v: &[[f32; 2]]) -> f64 {
    v.iter()
        .map(|f| f64::from(f[0]).powi(2) + f64::from(f[1]).powi(2))
        .sum()
}

#[test]
fn sample_on_layer_b_and_c_renders_bit_identical_to_layer_a() {
    let a = render(LayerId::SynthA, 67.0 / 127.0, 4096);
    assert!(energy(&a) > 0.0, "the sample sounds on layer A");
    for layer in &LAYERS[1..] {
        assert_eq!(a, render(*layer, 67.0 / 127.0, 4096), "{layer:?}");
    }
}

#[test]
fn sample_layer_gain_follows_the_squared_fader_on_every_layer() {
    for layer in LAYERS {
        let full = energy(&render(layer, 1.0, 4096));
        for v in [67.0f32, 25.0] {
            let part = energy(&render(layer, v / 127.0, 4096));
            let amp = (part / full).sqrt();
            let want = f64::from((v / 127.0) * (v / 127.0));
            assert!(
                (amp / want - 1.0).abs() < 1e-3,
                "{layer:?} v={v} {amp} {want}"
            );
        }
    }
}

#[test]
fn sample_layer_levels_are_independent_per_layer() {
    // Only layer C is in the scene mask. Muting layer B's fader must leave C's output unchanged.
    let run = |b_level: f32| {
        let mut e = Stage4Engine::new(48_000.0);
        e.layer_levels[LayerId::SynthB as usize] = MorphParameter::new(b_level);
        e.scene.scene_1_mask = 1 << LayerId::SynthC as u8;
        e.synth_c.osc_mode = SynthOscMode::Sample;
        e.synth_c.load_sample(Some(tone()));
        e.handle_midi(MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        });
        (0..2048)
            .map(|_| {
                let f = e.render_frame_multi();
                [f[0], f[1]]
            })
            .collect::<Vec<_>>()
    };
    let muted = run(0.0);
    assert!(energy(&muted) > 0.0, "layer C sounds");
    assert_eq!(muted, run(0.8), "layer B's fader does not touch layer C");
}
