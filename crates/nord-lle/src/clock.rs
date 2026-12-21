//! Virtual time: who owns time in the engine.
//!
//! One ARM timer tick is 1/24,000 s (D130). One DSP pass period (one bus tick) is two audio
//! frames at `F = 1,388,875 / 32` Hz (`dsp-frame-rate.md`, `nord_sharc::audio_clock`), so passes
//! per tick are `1,388,875 / 1,536,000`. The passes owed after `t` ticks are `floor(t * NUM / DEN)`: integer
//! arithmetic only, so equal inputs give equal pass schedules on every host.

/// Numerator of passes per ARM tick (`F / 2 / 24,000` with `F = 1,388,875 / 32` Hz and 2 frames
/// per pass, `dsp-frame-rate.md`).
///
/// ASSUMED: the inputs `MASTER_CLOCK_HZ` (`audio_clock.rs`), `FRAMES_PER_PASS` (`audio_clock.rs`),
/// and `TIMER_HZ` (`tick_budget.rs`, 24 MHz input clock behind `PRD34 = 1,000`) are themselves
/// ASSUMED until measured on the unit. The integer arithmetic is cross-checked by
/// `the_ratio_is_the_derived_audio_clock_over_the_arm_tick` and
/// `assumption_cross_checks.rs::pass_ratio_matches_exact_master_clock_arithmetic`.
pub const PASS_NUM: u64 = 1_388_875;
/// Denominator of passes per ARM tick (`tools/arm_dsp_link.py` `PASS_DEN`); provenance as
/// [`PASS_NUM`] (ASSUMED).
pub const PASS_DEN: u64 = 1_536_000;

/// Passes elapsed after `ticks` ARM timer ticks.
pub fn passes_due(ticks: u64) -> u64 {
    ticks * PASS_NUM / PASS_DEN
}

/// Counts ARM ticks and the passes already run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub ticks: u64,
    pub passes: u64,
}

impl Clock {
    /// Advances one ARM tick; returns the DSP passes now owed.
    pub fn tick(&mut self) -> u64 {
        self.ticks += 1;
        let owed = passes_due(self.ticks) - self.passes;
        self.passes += owed;
        owed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_python_harness_values() {
        // 1 tick: 0 passes (0.9042), 2 ticks: 1, 24,000 ticks (1 s): 21,701 passes
        assert_eq!(passes_due(1), 0);
        assert_eq!(passes_due(2), 1);
        assert_eq!(passes_due(24_000), 21_701);
    }

    #[test]
    fn the_ratio_is_the_derived_audio_clock_over_the_arm_tick() {
        // `audio_clock` is the one place the frame rate and frames per pass live; this integer
        // ratio must stay its exact value (`F / 2 / 24,000`, no rounding anywhere)
        use nord_sharc::audio_clock::{FRAMES_PER_PASS, FRAME_RATE_HZ};
        let passes_per_s = FRAME_RATE_HZ / f64::from(FRAMES_PER_PASS);
        assert_eq!(PASS_NUM as f64 / PASS_DEN as f64, passes_per_s / 24_000.0);
        assert_eq!(passes_per_s, 21_701.171_875);
    }

    #[test]
    fn ticks_hand_out_passes_without_drift() {
        let mut c = Clock::default();
        let total: u64 = (0..24_000).map(|_| c.tick()).sum();
        assert_eq!((total, c.passes, c.ticks), (21_701, 21_701, 24_000));
        assert!(
            (0..100).all(|_| c.tick() <= 1),
            "never more than one pass per tick"
        );
    }
}
