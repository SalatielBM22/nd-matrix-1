//! The feedback effect stages the firmware installs after the delay (all opt-in), as one hook for
//! `process_delay`: `fw_delay_chorus`, `fw_delay_space`, `fw_delay_vibe`, `fw_delay_flam`. The
//! effect types are exclusive, so at most one stage acts.

use super::LayerFxChain;

impl LayerFxChain {
    /// Whether a firmware stage stands in for the engine's effect on the repeats.
    pub(super) fn delay_stage_active(&self) -> bool {
        self.delay_chorus_active()
            || self.delay_space_active()
            || self.delay_vibe_active()
            || self.delay_flam_active()
    }

    /// The delay is off: every stage starts clean next time.
    pub(super) fn park_delay_stages(&mut self) {
        self.delay_chorus.park();
        self.delay_space.park();
        self.delay_vibe.park();
        self.delay_flam.park();
    }

    /// The delay output through the stage of the selected effect, unchanged without one.
    #[inline]
    pub(super) fn process_delay_stages(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let frame = self.process_delay_chorus(frame);
        let frame = self.process_delay_space(frame);
        let frame = self.process_delay_vibe(frame);
        self.process_delay_flam(frame)
    }

    /// `kDlyFbkAmt` as set: the loop's `delay_feedback` stops at 0.95, the knob does not.
    pub(super) fn delay_knob(&self) -> f32 {
        if self.delay_feedback == self.delay_feedback_knob.min(0.95) {
            self.delay_feedback_knob
        } else {
            self.delay_feedback // set directly, not by a program or morph
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fx::DelayFeedbackFx;

    #[test]
    fn without_a_switch_no_stage_acts() {
        for fx in [
            DelayFeedbackFx::Off,
            DelayFeedbackFx::Chorus,
            DelayFeedbackFx::Vibe,
            DelayFeedbackFx::Space,
            DelayFeedbackFx::Flam,
        ] {
            let mut c = LayerFxChain::new_native(48_000.0);
            c.delay_fx = fx;
            assert!(!c.delay_stage_active(), "{fx:?}");
            assert_eq!(c.process_delay_stages([0.5, -0.25]), [0.5, -0.25]);
            c.park_delay_stages();
        }
    }

    #[test]
    fn the_knob_passes_the_loop_ceiling() {
        let mut c = LayerFxChain::new_native(48_000.0);
        (c.delay_feedback, c.delay_feedback_knob) = (0.95, 1.0);
        assert_eq!(c.delay_knob(), 1.0);
        c.delay_feedback = 0.25;
        assert_eq!(c.delay_knob(), 0.25);
    }
}
