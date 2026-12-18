//! Rack bypass of a layer FX chain (`LayerFxChain::bypass`): the dry input passes, the effect
//! state stays untouched, and the switch fades over [`RAMP_SECONDS`] so neither direction clicks.
//!
//! This is the plugin's per-layer "FX on" parameter (`fxx_on_*`) and the power button of the
//! modern Effects bay. It is not a firmware feature: the hardware has per-unit On switches only.
//! Plain field arithmetic, allocation free.

/// ASSUMED: fade length of the bypass switch. 5 ms is under the audible click threshold for a
/// wet / dry step and short enough to feel immediate; confirm by ear on a long Hall tail.
pub(super) const RAMP_SECONDS: f32 = 0.005;

/// Wet share of one rack: `1.0` = fully processed (the default), `0.0` = dry and skipped.
#[derive(Clone, Copy, Debug)]
pub(super) struct BypassRamp {
    wet: f32,
    step: f32,
}

impl BypassRamp {
    pub(super) fn new(sample_rate: f32) -> Self {
        Self {
            wet: 1.0,
            step: 1.0 / (RAMP_SECONDS * sample_rate).max(1.0),
        }
    }

    pub(super) fn wet(&self) -> f32 {
        self.wet
    }

    /// Moves one frame toward the target and returns the wet share.
    #[inline]
    pub(super) fn advance(&mut self, bypass: bool) -> f32 {
        let target = if bypass { 0.0 } else { 1.0 };
        let d = target - self.wet;
        // Snap on the last step: a sum of 1/240 steps does not land on 0 exactly.
        self.wet = if d.abs() <= self.step * 1.001 {
            target
        } else {
            self.wet + self.step.copysign(d)
        };
        self.wet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn untouched_ramp_stays_fully_wet() {
        let mut r = BypassRamp::new(48_000.0);
        assert_eq!(r.advance(false), 1.0);
    }

    #[test]
    fn ramp_reaches_dry_in_five_ms_and_back() {
        let mut r = BypassRamp::new(48_000.0);
        let down = (0..240).map(|_| r.advance(true)).last().unwrap();
        assert_eq!(down, 0.0);
        let up = (0..240).map(|_| r.advance(false)).last().unwrap();
        assert_eq!(up, 1.0);
    }
}
