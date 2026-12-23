//! The delay feedback effect `CHOR` as the firmware installs it (`FirmwareFx::delay_fb_chorus`,
//! opt-in, `docs/research/fx-delay-chorus.md`).
//!
//! The delay unit installs two stage records: the delay routine and, after it on the same buffer,
//! a second routine for the feedback effect. For `kDlyFbFxType` 6 and 7 that routine is the Mod 2
//! chorus (`0x123798`, `0x1238EB`). So the chorus processes the whole delay output, dry signal
//! included, once: it is not inside the feedback loop. The default engine path puts its own
//! chorus on the repeats, inside the loop.
//!
//! Provenance: VERIFIED that the words the ARM writes equal those of Mod 2 `CHOR` at rate 32 and
//! `CHOR` variation at rate 85 with [`amount`] (synth and piano units, `tools/fx_delay_chorus.py
//! words`, 0 mismatches), and that the routine processes the delay output (`... wiring`, live
//! oracle). ASSUMED: no hardware recording confirms that the first, dry note is coloured. The organ
//! unit installs no such record, so organ chains keep the engine path. Not ported: the delay's
//! feedback all-pass words that also change with the type.

use super::fw_mod2::FwMod2Stage;
use super::{DelayFeedbackFx, LayerFxChain};

/// `kFx2Rate` value of the chorus words the delay installs: plain, variation. VERIFIED (words).
const RATE: [u32; 2] = [32, 85];
/// `kFx2Amt` value at `kDlyFbkAmt` 0: plain, variation. It falls to [`AMOUNT_AT_FULL`] at 127.
const AMOUNT_AT_ZERO: [u32; 2] = [64, 100];
/// `kFx2Amt` value of both at `kDlyFbkAmt` 127.
const AMOUNT_AT_FULL: u32 = 32;

/// The Mod 2 amount of the delay chorus for a delay `feedback` in `0..=1`:
/// `hi - ceil((hi - 32) fb / 127)` of the 7 bit `kDlyFbkAmt` value `fb`.
/// VERIFIED: all 128 values on the synth unit, 6 on the piano unit (`tools/fx_delay_chorus.py`).
pub(super) fn amount(variation: bool, feedback: f32) -> u32 {
    let fb = (feedback.clamp(0.0, 1.0) * 127.0).round() as u32;
    let hi = AMOUNT_AT_ZERO[usize::from(variation)];
    hi - ((hi - AMOUNT_AT_FULL) * fb).div_ceil(127)
}

/// The stage of a chain: built on first use (or by `reserve_firmware_stages`), re-initialised in
/// place when it starts again or changes variation.
#[derive(Debug, Clone, Default)]
pub(super) struct DelayChorus {
    stage: Option<Box<FwMod2Stage>>,
    live: bool,
}

impl DelayChorus {
    /// A new stage in the state every start uses: one call per 2 frames, the firmware rate.
    fn fresh(variation: bool, amount: u32, fs: f32) -> FwMod2Stage {
        let mut st = FwMod2Stage::new(variation, RATE[usize::from(variation)], amount, fs);
        st.set_short_calls(true);
        st
    }

    /// Allocates the stage ahead of the first use (no allocation on the audio path).
    pub(super) fn reserve(&mut self, fs: f32) {
        if self.stage.is_none() {
            self.stage = Some(Box::new(Self::fresh(false, AMOUNT_AT_ZERO[0], fs)));
        }
    }

    /// The effect is off: the next start begins from an empty ring.
    pub(super) fn park(&mut self) {
        self.live = false;
    }

    /// Pushes one frame of the delay output through the chorus.
    #[inline]
    fn process(&mut self, variation: bool, feedback: f32, fs: f32, frame: [f32; 2]) -> [f32; 2] {
        let v = amount(variation, feedback);
        let live = std::mem::replace(&mut self.live, true);
        match &mut self.stage {
            Some(st) if live && st.variation() == variation => {
                st.set_params(RATE[usize::from(variation)], v)
            }
            Some(st) => **st = Self::fresh(variation, v, fs),
            slot => *slot = Some(Box::new(Self::fresh(variation, v, fs))),
        }
        match &mut self.stage {
            Some(st) => st.process_frame(frame),
            None => frame,
        }
    }
}

impl LayerFxChain {
    /// Whether the delay feedback effect runs as the firmware chorus on the delay output.
    pub(super) fn delay_chorus_active(&self) -> bool {
        self.firmware_fx.delay_fb_chorus
            && self.delay_fx == DelayFeedbackFx::Chorus
            && !self.organ_unit
    }

    /// `kDlyFbkAmt` as set: the loop's `delay_feedback` stops at 0.95, the knob does not.
    fn delay_knob(&self) -> f32 {
        if self.delay_feedback == self.delay_feedback_knob.min(0.95) {
            self.delay_feedback_knob
        } else {
            self.delay_feedback // set directly, not by a program or morph
        }
    }

    /// The stage after the delay: passes `frame` through unchanged unless the chorus is active.
    #[inline]
    pub(super) fn process_delay_chorus(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.delay_chorus_active() {
            self.delay_chorus.park();
            return frame;
        }
        let (variation, feedback, fs) =
            (self.delay_fx_variation, self.delay_knob(), self.sample_rate);
        self.delay_chorus.process(variation, feedback, fs, frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 43_402.344;

    fn chain(on: bool, fx: DelayFeedbackFx, variation: bool) -> LayerFxChain {
        let mut c = LayerFxChain::new_native(FS);
        c.delay_enabled = true;
        c.delay_time_ms = 20.0;
        c.delay_feedback = 0.5;
        c.delay_mix = 0.5;
        c.delay_fx = fx;
        c.delay_fx_variation = variation;
        c.firmware_fx.delay_fb_chorus = on;
        c
    }

    fn render(c: &mut LayerFxChain, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|i| {
                let x = if i < 400 {
                    (i as f32 * 0.14).sin() * 0.5
                } else {
                    0.0
                };
                c.process_delay([x, x][0], [x, x][1], 120.0, 1.0 / FS)
            })
            .collect()
    }

    #[test]
    fn the_amount_falls_from_the_top_value_to_32_with_feedback() {
        assert_eq!([amount(false, 0.0), amount(false, 1.0)], [64, 32]);
        assert_eq!([amount(true, 0.0), amount(true, 1.0)], [100, 32]);
        // kDlyFbkAmt 1, 64 and 96.
        let at = |v, fb: u32| amount(v, fb as f32 / 127.0);
        assert_eq!([at(false, 1), at(false, 64), at(false, 96)], [63, 47, 39]);
        assert_eq!([at(true, 1), at(true, 64), at(true, 96)], [99, 65, 48]);
    }

    #[test]
    fn the_amount_follows_the_knob_above_the_loop_ceiling() {
        let mut c = chain(true, DelayFeedbackFx::Chorus, false);
        // A program load or morph at `kDlyFbkAmt` 127: the loop stops at 0.95.
        (c.delay_feedback, c.delay_feedback_knob) = (0.95, 1.0);
        assert_eq!(amount(false, c.delay_knob()), 32);
        // A value set directly afterwards wins over the stale knob.
        c.delay_feedback = 0.25;
        assert_eq!(c.delay_knob(), 0.25);
    }

    #[test]
    fn the_chorus_runs_on_the_whole_delay_output_and_not_in_the_loop() {
        for variation in [false, true] {
            let got = render(&mut chain(true, DelayFeedbackFx::Chorus, variation), 4000);
            // The same delay without a feedback effect, then the chorus stage on its output.
            let plain = render(&mut chain(false, DelayFeedbackFx::Off, variation), 4000);
            let mut st = DelayChorus::fresh(variation, amount(variation, 0.5), FS);
            let want: Vec<_> = plain.iter().map(|&f| st.process_frame(f)).collect();
            assert!(got == want, "variation {variation}");
            assert!(got[2..400] != plain[..398], "the dry note is processed too");
        }
    }

    #[test]
    fn other_effects_organ_chains_and_the_default_keep_the_engine_path() {
        let engine = render(&mut chain(false, DelayFeedbackFx::Chorus, false), 3000);
        let mut organ = chain(true, DelayFeedbackFx::Chorus, false);
        organ.organ_unit = true;
        assert!(render(&mut organ, 3000) == engine);
        let vibe = render(&mut chain(false, DelayFeedbackFx::Vibe, false), 3000);
        assert!(render(&mut chain(true, DelayFeedbackFx::Vibe, false), 3000) == vibe);
        assert!(render(&mut chain(true, DelayFeedbackFx::Chorus, false), 3000) != engine);
    }

    #[test]
    fn a_reserved_stage_and_a_restart_render_like_a_new_chain() {
        let fresh = render(&mut chain(true, DelayFeedbackFx::Chorus, false), 2000);
        let mut used = chain(true, DelayFeedbackFx::Chorus, true);
        used.reserve_firmware_stages();
        render(&mut used, 2000);
        let mut restarted = chain(true, DelayFeedbackFx::Chorus, false);
        restarted.delay_chorus = used.delay_chorus;
        restarted.delay_chorus.park();
        assert!(render(&mut restarted, 2000) == fresh);
    }
}
