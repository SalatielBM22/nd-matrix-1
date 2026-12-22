//! Opt-in cabinet colour for the native Model 122 rotary (`OrganLayer::rotary_cabinet`).
//!
//! The native rotary hands the crossover bands straight to the Doppler lines, so against the
//! firmware Leslie (`0x1256AD` + `0x1237F8` + the 402-tap FIR0 cabinet) it is bright above 8 kHz
//! and dark in the mid band (`docs/research/lle-leslie-amp-compare.md`, D356: 2 to 8 kHz -8.1 /
//! -9.8 dB, 8 to 16 kHz +13.7 dB). This stage is a high shelf plus a 4-pole low-pass per channel,
//! fitted to those band deltas. It does not model the 402-tap response; it only moves the three
//! band levels. Default off; see `docs/research/organ-rotary-cabinet.md`.
//!
//! Allocation free: two biquads per channel, state in the struct.

use std::f64::consts::PI;

/// EMPIRICAL: high-shelf corner, gain and low-pass corner / Q fitted by grid search to the five
/// band levels of the `fw_adv_tail_slow` / `_fast` rows of D356 on the synthetic chord
/// (`NS4_CAB=on leslie_amp_compare`, rows `nat_rot_*_norm`). Residual (this stage minus firmware,
/// dB, sub / low / mid / pres / bril): slow +0.8 / +2.4 / -0.4 / +0.7 / -3.2, fast +2.0 / +0.9 /
/// +1.3 / -1.5 / -0.5. One synthetic chord, not hardware, not the 402-tap response.
pub const SHELF_HZ: f32 = 600.0;
/// EMPIRICAL: High-shelf gain in dB. Fit and residuals as for [`SHELF_HZ`] (docs/research/organ-rotary-cabinet.md).
pub const SHELF_DB: f32 = 12.0;
/// EMPIRICAL: Corner of both low-pass sections. Fit and residuals as for [`SHELF_HZ`] (docs/research/organ-rotary-cabinet.md).
pub const LP_HZ: f32 = 5_000.0;
/// EMPIRICAL: Q of both low-pass sections. Fit and residuals as for [`SHELF_HZ`] (docs/research/organ-rotary-cabinet.md).
pub const LP_Q: f32 = 0.55;

#[derive(Debug, Clone, Copy, Default)]
struct Biquad {
    b: [f32; 3],
    a: [f32; 2],
    x: [f32; 2],
    y: [f32; 2],
}

impl Biquad {
    fn run(&mut self, x: f32) -> f32 {
        let y = self.b[0] * x + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x, self.x[0]];
        self.y = [y, self.y[0]];
        y
    }

    fn set(&mut self, b: [f64; 3], a: [f64; 3]) {
        self.b = [
            (b[0] / a[0]) as f32,
            (b[1] / a[0]) as f32,
            (b[2] / a[0]) as f32,
        ];
        self.a = [(a[1] / a[0]) as f32, (a[2] / a[0]) as f32];
    }
}

/// High shelf then two cascaded low-pass sections, both channels.
#[derive(Debug, Clone, Copy, Default)]
pub struct RotaryCabinet {
    shelf: [Biquad; 2],
    lp: [Biquad; 2],
    lp2: [Biquad; 2],
}

impl RotaryCabinet {
    /// Builds the stage at `fs` Hz with the fitted constants.
    pub fn new(fs: f32) -> Self {
        Self::with(fs, SHELF_HZ, SHELF_DB, LP_HZ, LP_Q)
    }

    /// Builds the stage with explicit corners (used by the fit tool and tests).
    pub fn with(fs: f32, shelf_hz: f32, shelf_db: f32, lp_hz: f32, lp_q: f32) -> Self {
        let fs = f64::from(fs);
        let mut c = Self::default();
        // RBJ high shelf, slope S = 1.
        let a = 10f64.powf(f64::from(shelf_db) / 40.0);
        let w = 2.0 * PI * f64::from(shelf_hz).min(0.49 * fs) / fs;
        let (cw, sw) = (w.cos(), w.sin());
        let alpha = sw / 2.0 * 2f64.sqrt();
        let r = 2.0 * a.sqrt() * alpha;
        let b = [
            a * ((a + 1.0) + (a - 1.0) * cw + r),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cw),
            a * ((a + 1.0) + (a - 1.0) * cw - r),
        ];
        let aa = [
            (a + 1.0) - (a - 1.0) * cw + r,
            2.0 * ((a - 1.0) - (a + 1.0) * cw),
            (a + 1.0) - (a - 1.0) * cw - r,
        ];
        // RBJ low-pass, corner guarded to the stable band.
        let w = 2.0 * PI * f64::from(lp_hz).clamp(10.0, 0.49 * fs) / fs;
        let (cw, sw) = (w.cos(), w.sin());
        let alpha = sw / (2.0 * f64::from(lp_q.max(0.1)));
        let lb = [(1.0 - cw) / 2.0, 1.0 - cw, (1.0 - cw) / 2.0];
        let la = [1.0 + alpha, -2.0 * cw, 1.0 - alpha];
        for ch in 0..2 {
            c.shelf[ch].set(b, aa);
            c.lp[ch].set(lb, la);
            c.lp2[ch].set(lb, la);
        }
        c
    }

    /// One stereo frame.
    #[inline]
    pub fn process(&mut self, x: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|ch| self.lp2[ch].run(self.lp[ch].run(self.shelf[ch].run(x[ch]))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steady-state gain in dB at `hz` (sine, last quarter of 1 s).
    fn gain_db(hz: f32) -> f32 {
        let fs = 44_100.0_f32;
        let mut c = RotaryCabinet::new(fs);
        let n = fs as usize;
        let mut peak = 0.0_f32;
        for i in 0..n {
            let x = (std::f32::consts::TAU * hz * i as f32 / fs).sin();
            let y = c.process([x, x])[0];
            if i > 3 * n / 4 {
                peak = peak.max(y.abs());
            }
        }
        20.0 * peak.log10()
    }

    #[test]
    fn passes_lows_boosts_mid_and_presence_and_cuts_the_top() {
        assert!(gain_db(100.0).abs() < 1.0);
        assert!(gain_db(3_000.0) > 5.0);
        assert!(gain_db(12_000.0) < -6.0);
    }

    #[test]
    fn layer_default_has_no_cabinet_and_opt_in_moves_the_bands() {
        use crate::organ::{OrganLayer, RotarySpeed};
        let fs = 48_000.0_f32;
        let band = |cab: bool, hz: f32| {
            let mut o = OrganLayer::new(fs);
            o.rotary_speed = RotarySpeed::Slow;
            assert!(o.rotary_cabinet.is_none());
            if cab {
                o.rotary_cabinet = Some(RotaryCabinet::new(fs));
            }
            let n = 48_000;
            let mut e = 0.0_f64;
            for i in 0..n {
                let x = 0.05 * (std::f32::consts::TAU * hz * i as f32 / fs).sin();
                let [l, r] = o.process_external_rotary(x);
                if i > n / 2 {
                    e += f64::from(l * l + r * r);
                }
            }
            10.0 * e.log10()
        };
        // 12 kHz falls, 3 kHz rises, 100 Hz stays within 3 dB (opt-in vs default).
        assert!(band(true, 12_000.0) < band(false, 12_000.0) - 10.0);
        assert!(band(true, 3_000.0) > band(false, 3_000.0) + 5.0);
        assert!((band(true, 100.0) - band(false, 100.0)).abs() < 3.0);
    }

    #[test]
    fn output_is_finite_and_silent_input_stays_silent() {
        let mut c = RotaryCabinet::new(48_000.0);
        for _ in 0..1000 {
            assert_eq!(c.process([0.0, 0.0]), [0.0, 0.0]);
        }
        let y = c.process([1.0e3, -1.0e3]);
        assert!(y[0].is_finite() && y[1].is_finite());
    }
}
