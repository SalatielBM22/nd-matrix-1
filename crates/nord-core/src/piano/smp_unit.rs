//! Which unit the piano sample scale is counted in, and the voice gain that goes with it.
//!
//! The SMP multiplies a stroke by its own voice-record gain, not by the level word: the hold gain
//! is `0.21875 x level` ([`HOLD_GAIN`], VERIFIED, `docs/research/smp-slew.md` s6). The sample
//! scales of the engine are counted in one of two units:
//!
//! * **SMP gain unit** (`--firmware-piano-chain` 0.7464, `--piano-smp-ring` 2.0): per unit of the
//!   gain that multiplies the bus. A voice needs the hold gain whether or not the slew runs, and
//!   the extra voice the SMP mutes must not be started.
//! * **Level unit** (legacy 0.55, bus 0.5): per unit of level word, calibrated against clips
//!   (D331). The slew output is then only the envelope shape, so its hold gain is divided out.
//!
//! Evidence for the pairing: `docs/research/piano-optin-consumer-scales.md`.

use super::slew_voice::HOLD_GAIN;
use super::PianoLayer;

impl PianoLayer {
    /// True when the sample scale is counted per unit of SMP voice gain (see the module docs).
    /// `--firmware-piano-bus` stays in the level unit (0.5 next to the calibrated 0.55).
    pub(super) fn smp_gain_unit(&self) -> bool {
        self.smp_ring_scale || self.receiver_chain_scale
    }
}

/// Factor on a voice's `amp x env x slew` product so that it matches the unit of the sample scale.
/// `smp_voice` is a stroke voice of a sound with a level model (`.npno`): the hold gain is known
/// for those only. Exactly `1.0` for every other voice (synthetic, SFZ) and for the default engine.
#[inline]
pub(super) fn voice_gain_factor(smp_gain_unit: bool, smp_voice: bool, slewed: bool) -> f32 {
    match (smp_voice, smp_gain_unit, slewed) {
        // The SMP applies its hold gain to every voice; the slew already carries it.
        (true, true, false) => HOLD_GAIN,
        // The level unit was calibrated on the level word: take the slew as a shape.
        (true, false, true) => 1.0 / HOLD_GAIN,
        _ => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::npno_level::{test_image, NpnoLevel};
    use super::super::{NpnoSound, PianoLayer};
    use super::*;
    use std::sync::Arc;

    /// Class 5 sound (main voice plus the extra voice the SMP mutes) with constant samples.
    fn layer(set: impl Fn(&mut PianoLayer)) -> PianoLayer {
        let mut image = test_image(60, &[(0, 66, 0), (0, 56, 16), (0, 36, 46)], 40);
        image[0x44] = 5;
        let mut snd = NpnoSound::new_synthetic("fw", 60, &[0.2; 4096], 48_000.0);
        let stroke = snd.strokes[0].clone();
        snd.strokes = vec![stroke; 3];
        snd.firmware_level = NpnoLevel::parse(&image).map(Arc::new);
        let mut layer = PianoLayer::new(48_000.0);
        layer.set_sound(Some(Arc::new(snd)));
        set(&mut layer);
        layer
    }

    fn peak(set: impl Fn(&mut PianoLayer)) -> (f32, usize) {
        let mut l = layer(set);
        l.note_on(60, 100);
        let voices = l.voices.iter().filter(|v| v.active).count();
        let p = (0..64)
            .map(|_| l.render_frame()[0].abs())
            .fold(0.0f32, f32::max);
        (p, voices)
    }

    fn db(a: f32, b: f32) -> f32 {
        20.0 * (a / b).log10()
    }

    #[test]
    fn factor_is_one_for_the_default_and_for_synthetic_voices() {
        assert_eq!(voice_gain_factor(false, true, false), 1.0);
        for unit in [false, true] {
            for slewed in [false, true] {
                assert_eq!(voice_gain_factor(unit, false, slewed), 1.0);
            }
        }
        assert_eq!(voice_gain_factor(true, true, true), 1.0);
        assert_eq!(voice_gain_factor(true, true, false), 0.21875);
        assert_eq!(voice_gain_factor(false, true, true), 1.0 / 0.21875);
    }

    #[test]
    fn only_chain_and_ring_count_in_smp_gain() {
        assert!(!layer(|_| {}).smp_gain_unit());
        assert!(!layer(|l| l.firmware_bus_scale = true).smp_gain_unit());
        assert!(layer(|l| l.receiver_chain_scale = true).smp_gain_unit());
        assert!(layer(|l| l.smp_ring_scale = true).smp_gain_unit());
    }

    #[test]
    fn chain_and_ring_without_the_slew_start_at_the_slewed_level() {
        for set in [
            (|l: &mut PianoLayer| l.receiver_chain_scale = true) as fn(&mut PianoLayer),
            |l: &mut PianoLayer| l.smp_ring_scale = true,
        ] {
            let (still, n) = peak(set);
            let (slewed, m) = peak(|l| {
                set(l);
                l.firmware_slew = true;
            });
            assert_eq!((n, m), (1, 1), "the muted extra voice is not started");
            assert!(db(still, slewed).abs() < 0.05, "{still} vs {slewed}");
        }
    }

    /// The level unit keeps its level under the slew: only the voice count differs (the default
    /// also starts the extra voice the SMP mutes).
    #[test]
    fn slew_in_the_level_unit_keeps_the_main_voice_level() {
        let (plain, two) = peak(|_| {});
        let (slewed, one) = peak(|l| l.firmware_slew = true);
        assert_eq!((two, one), (2, 1));
        let mut main_only = layer(|_| {});
        main_only.note_on(60, 100);
        for v in main_only.voices.iter_mut().filter(|v| v.extra) {
            v.active = false;
        }
        let want = (0..64)
            .map(|_| main_only.render_frame()[0].abs())
            .fold(0.0f32, f32::max);
        assert!(db(slewed, want).abs() < 0.05, "{slewed} vs {want}");
        assert!(slewed < plain);
    }

    #[test]
    fn chain_sits_the_hold_gain_below_the_bare_receiver_scale() {
        let (plain, _) = peak(|l| l.firmware_slew = true);
        let (chain, _) = peak(|l| {
            l.firmware_slew = true;
            l.receiver_chain_scale = true;
        });
        // 0.7464 x 0.21875 against 0.55 per level word.
        let want = db(
            super::super::downstream::receiver_path_sample_scale() * HOLD_GAIN,
            super::super::downstream::LEGACY_SAMPLE_SCALE,
        );
        assert!(
            (db(chain, plain) - want).abs() < 0.05,
            "{}",
            db(chain, plain)
        );
        assert!((want + 10.55).abs() < 0.05, "{want}");
    }

    #[test]
    fn a_sound_without_a_level_model_gets_no_hold_gain() {
        // SFZ instruments have strokes but no `.npno` level model.
        let level = |chain: bool| {
            let mut snd = NpnoSound::new_synthetic("sfz", 60, &[0.2; 4096], 48_000.0);
            snd.firmware_level = None;
            let mut l = PianoLayer::new(48_000.0);
            l.set_sound(Some(Arc::new(snd)));
            l.receiver_chain_scale = chain;
            l.note_on(60, 100);
            (0..64)
                .map(|_| l.render_frame()[0].abs())
                .fold(0.0f32, f32::max)
        };
        // Only the sample scale changes: 0.7464 against 0.55.
        let step = db(level(true), level(false));
        assert!((step - db(0.7464, 0.55)).abs() < 0.01, "{step}");
    }
}
