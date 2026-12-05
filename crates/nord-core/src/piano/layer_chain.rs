//! Piano layer level: the native fader against the words the firmware sends to the FX DSPs.
//!
//! `tools/arm_piano_layer_chain.py` runs the real handler `0xC011A7A4` (ids `0xB7`, `0xB8`) and the
//! real sender `0xC023195C` on the real mixer object of the settled ARM emulator and records the
//! words written to FX core 1 (layer A, `DM(0xC2893)`, `DM(0xC2894)`) and FX core 2 (layer B,
//! `DM(0xC2802)`, `DM(0xC2803)`) for each layer level. They equal `(v / 127)^2` with the Reverb
//! GLOBAL flag off (scale cell 1.0), 40 of 40 cases, `docs/research/piano-layer-law-chain.md`.
//! The FX consumer reads such a word as `max(t, 0)`, so the sentinel `-0.05` of level 0 mutes.

/// VERIFIED: words the firmware sends for piano layer level `v`, both layers, Reverb GLOBAL off,
/// from `tools/arm_piano_layer_chain.py` (run on OS v1.66, `docs/research/piano-layer-law-chain.md`),
/// max relative difference to the table below 1e-6. Level 0 sends the sentinel `-0.05`, which the
/// FX consumer clamps to a gain of 0.
const FIRMWARE_WORDS: [(u8, f32); 10] = [
    (0, -0.05),
    (1, 0.000_062),
    (2, 0.000_248),
    (10, 0.0062),
    (32, 0.063_488_1),
    (63, 0.246_078_5),
    (64, 0.253_952_5),
    (100, 0.620_001_2),
    (126, 0.984_314),
    (127, 1.0),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Stage4Engine;
    use crate::midi::MidiEvent;
    use crate::morph::{LayerId, MorphParameter};
    use crate::piano::downstream::layer_gain;
    use crate::piano::PianoLayer;

    #[test]
    fn the_native_fader_equals_the_firmware_word_at_every_traced_level() {
        for (v, word) in FIRMWARE_WORDS {
            let native = layer_gain(f32::from(v) / 127.0, true);
            let want = word.max(0.0);
            assert!(
                (native - want).abs() <= 1e-6 * want.max(1.0),
                "v={v}: native {native} firmware {want}"
            );
        }
    }

    #[test]
    fn the_firmware_layer_law_is_the_default() {
        assert!(PianoLayer::new(48_000.0).firmware_layer_law);
    }

    /// Engine path at the default options: RMS of a held note at level `level` against level 1.0.
    fn level_ratio(level: f32) -> f64 {
        let rms = |lvl: f32| {
            let mut e = Stage4Engine::new(44_100.0);
            e.scene.scene_1_mask = 1 << LayerId::PianoA as u8;
            e.layer_levels[LayerId::PianoA as usize] = MorphParameter::new(lvl);
            e.handle_midi(MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            });
            let mut sum = 0.0f64;
            for _ in 0..8192 {
                let f = e.render_frame_multi();
                sum += f64::from(f[0]) * f64::from(f[0]) + f64::from(f[1]) * f64::from(f[1]);
            }
            sum.sqrt()
        };
        rms(level) / rms(1.0)
    }

    #[test]
    fn a_default_engine_follows_the_squared_fader() {
        // Level 64 / 127: the firmware word is 0.2540 (-11.9 dB); the linear fader read -5.9 dB.
        let level = 64.0 / 127.0;
        let ratio = level_ratio(level);
        let want = f64::from(FIRMWARE_WORDS[6].1);
        assert!(
            (ratio / want - 1.0).abs() < 0.02,
            "ratio {ratio} firmware {want}"
        );
    }
}
