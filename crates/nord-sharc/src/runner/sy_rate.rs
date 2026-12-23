//! Audio interrupts of the sample chips per bus pass (D1213, `docs/research/sy-pitch-sport3.md`).
//!
//! A pass is [`FRAMES_PER_PASS`] stereo frames. One SY interrupt renders two frames, so the SY
//! takes one interrupt per pass. The SMP keeps one interrupt per frame.

use crate::audio_clock::FRAMES_PER_PASS;
use std::sync::atomic::{AtomicBool, Ordering};

/// VERIFIED (SY audio interrupt of `SY1SY2`, two frames per interrupt, `sy-pitch-sport3.md`
/// section 6; checked by `sharc_ref/two_frames.rs`): interrupts per pass of the SY chip.
pub const SY_ISRS_PER_PASS: u32 = 1;
/// ASSUMED: interrupts per pass of the SMP chip, one frame each as `sy-smp-audio.md` s3 models it.
/// Its own two frame layout is not checked against the oracle.
pub const SMP_ISRS_PER_PASS: u32 = FRAMES_PER_PASS;

/// Environment variable that restores two SY interrupts per pass.
pub const LEGACY_SY_TWO_ISRS_ENV: &str = "NS4_LLE_LEGACY_SY_TWO_ISRS";

static LEGACY_SY_TWO_ISRS: AtomicBool = AtomicBool::new(false);

/// `--legacy-sy-two-isrs` (also `NS4_LLE_LEGACY_SY_TWO_ISRS=1`): the SY runs two interrupts per
/// pass without the voice cores' pitch link, as before D1213.
pub fn set_legacy_sy_two_isrs(on: bool) {
    LEGACY_SY_TWO_ISRS.store(on, Ordering::Relaxed);
}

/// Whether the SY runs the pre D1213 way (flag or environment variable).
pub fn legacy_sy_two_isrs() -> bool {
    LEGACY_SY_TWO_ISRS.load(Ordering::Relaxed)
        || std::env::var(LEGACY_SY_TWO_ISRS_ENV).is_ok_and(|v| !v.is_empty() && v != "0")
}

/// SY interrupts per pass with the legacy choice given.
pub const fn sy_isrs_of(legacy: bool) -> u32 {
    if legacy {
        FRAMES_PER_PASS
    } else {
        SY_ISRS_PER_PASS
    }
}

/// SY interrupts per pass of this process.
pub fn sy_isrs() -> u32 {
    sy_isrs_of(legacy_sy_two_isrs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sy_takes_one_interrupt_per_pass_and_legacy_takes_one_per_frame() {
        assert_eq!(sy_isrs_of(false), 1);
        assert_eq!(sy_isrs_of(true), FRAMES_PER_PASS);
        assert_eq!(SMP_ISRS_PER_PASS, FRAMES_PER_PASS);
    }
}
