//! The morphed `kFx1RateClkDiv` value of the firmware Mod 1 stages (opt-in
//! `FirmwareFx::mod1_rate_morph`, `--fx-mod1-rate-morph`).
//!
//! The morph dispatches a Q16.16 value and each Mod 1 type treats its fraction differently.
//! VERIFIED (ARM run of v1.66, `docs/research/morph-census.md` s5): types 0 to 5, 10 and 11 send
//! the word interpolated linearly between the two neighbouring steps (error 0.0004 of a step or
//! less at 40.25, 64.75 and 100.5); types 6 to 9 (A-WAH, WAH) send the word of the nearest step.

use super::LayerFxChain;

/// Distance to a whole step under which a morph sum counts as that step (the base is stored as
/// `steps / 127` in `f32`).
const WHOLE_STEP: f32 = 1.0e-3;

/// Stored 7 bit step and fraction of the morphed rate `steps` (`0..=127`) under `kFx1Type` `ty`.
pub(super) fn split_rate_steps(ty: Option<u8>, steps: f32) -> (u8, f32) {
    let x = steps.clamp(0.0, 127.0);
    if (x - x.round()).abs() < WHOLE_STEP || matches!(ty, Some(6..=9)) {
        return (x.round() as u8, 0.0);
    }
    (x.floor() as u8, x - x.floor())
}

impl LayerFxChain {
    /// Writes a morphed rate to the raw word the firmware stages read. A program without raw words
    /// (an engine edit) keeps its engine model.
    pub(super) fn set_mod1_rate_steps(&mut self, steps: f32) {
        if self.mod1_rate_raw.is_some() {
            let (raw, frac) = split_rate_steps(self.mod1_type_raw, steps);
            self.mod1_rate_raw = Some(raw);
            self.mod1_rate_frac = frac;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::{FirmwareFx, Mod1Type};
    use crate::morph::{MorphControllers, MorphParameter};

    fn chain(morph_on: bool, ty: u8) -> LayerFxChain {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.firmware_fx = FirmwareFx {
            mod1: true,
            pump: true,
            mod1_rate_morph: morph_on,
            ..FirmwareFx::OFF
        };
        fx.mod1_type = match ty {
            0 | 1 => Mod1Type::AutoPan,
            4 | 5 => Mod1Type::RingMod,
            _ => Mod1Type::AutoWah,
        };
        fx.mod1_type_raw = Some(ty);
        fx.mod1_rate_raw = Some(56);
        fx.mod1_amount = 1.0;
        fx.morph.mod1_rate = MorphParameter {
            base: 56.0 / 127.0,
            delta_wheel: 38.0 / 127.0,
            delta_aftertouch: 0.0,
            delta_pedal: 0.0,
        };
        fx
    }

    fn wheel(w: f32) -> MorphControllers {
        MorphControllers {
            mod_wheel: w,
            ..Default::default()
        }
    }

    fn run(fx: &mut LayerFxChain, w: f32) -> Vec<[f32; 2]> {
        (0..4096)
            .map(|_| {
                fx.apply_morph(&wheel(w));
                fx.process_mod1(0.5, 0.5, 1.0 / 48_000.0)
            })
            .collect()
    }

    #[test]
    fn the_fraction_is_kept_except_for_the_wah_types() {
        assert_eq!(split_rate_steps(Some(4), 65.5), (65, 0.5));
        assert_eq!(split_rate_steps(Some(0), 40.25), (40, 0.25));
        assert_eq!(split_rate_steps(Some(10), 100.5), (100, 0.5));
        assert_eq!(split_rate_steps(Some(6), 40.25), (40, 0.0));
        assert_eq!(split_rate_steps(Some(9), 100.5), (101, 0.0));
        assert_eq!(split_rate_steps(Some(4), 55.999_99), (56, 0.0));
        assert_eq!(split_rate_steps(Some(4), 400.0), (127, 0.0));
    }

    #[test]
    fn the_wheel_moves_the_raw_word_only_when_opted_in() {
        let half = wheel(0.25); // 56 + 38 / 4 = 65.5
        let mut off = chain(false, 4);
        off.apply_morph(&half);
        assert_eq!((off.mod1_rate_raw, off.mod1_rate_frac), (Some(56), 0.0));
        let mut on = chain(true, 4);
        on.apply_morph(&half);
        assert_eq!((on.mod1_rate_raw, on.mod1_rate_frac), (Some(65), 0.5));
        on.apply_morph(&wheel(0.0));
        assert_eq!((on.mod1_rate_raw, on.mod1_rate_frac), (Some(56), 0.0));
    }

    #[test]
    fn the_firmware_stages_play_the_morphed_rate() {
        for ty in [0, 4, 6] {
            assert_eq!(
                run(&mut chain(false, ty), 0.0),
                run(&mut chain(false, ty), 1.0),
                "type {ty}: the default ignores the morph"
            );
            assert_eq!(
                run(&mut chain(true, ty), 0.0),
                run(&mut chain(false, ty), 0.0),
                "type {ty}: wheel at rest changes nothing"
            );
            assert_ne!(
                run(&mut chain(true, ty), 1.0),
                run(&mut chain(true, ty), 0.0),
                "type {ty}: the wheel moves the rate"
            );
        }
    }

    #[test]
    fn a_fraction_of_a_step_is_audible() {
        let mut fx = chain(true, 4);
        let whole = run(&mut chain(true, 4), 0.0);
        fx.morph.mod1_rate.delta_wheel = 0.5 / 127.0; // 56.5
        assert_ne!(run(&mut fx, 1.0), whole);
    }
}
