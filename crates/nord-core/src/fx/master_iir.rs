//! Master 4-section filter of the FX DSP pass (optional stage of [`super::MasterBus`]).
//!
//! VERIFIED (D1081, `tools/fx_input_path.py FX/core1_sram.bin interp`, v1.66 image in `sharc-org`):
//! it is a **2x interpolator** on the summed bus. Two stereo frames of the accumulator `0xC2862`
//! give four of `0xC2872`: a zero is stuffed after every frame, the gain is 2, and the four
//! transposed direct form II sections (`fw_coeffs::MASTER_IIR_WORDS`, PM `0x945F2..0x94605`) run at
//! twice the frame rate. The model matches the oracle to 5 decimals
//! (`both_phases_match_the_oracle_output`). At the firmware rate (43,402.34 Hz) it is within 0.01 dB
//! of flat to 16 kHz and -2.7 dB at 20 kHz.
//!
//! The engine has one output rate, so it keeps one of the two phases. ASSUMED: the sections run at
//! twice the **host** rate (corner scaled by host / 43,402 Hz) and the phase at the stuffed sample is
//! the one kept; both phases are within 0.03 dB of flat to 18 kHz at 44.1 and 48 kHz (computed from
//! the words; 20 kHz reads -0.2 to -2 dB where the firmware reads -2.7 dB).

use super::biquad::Biquad;
use super::fw_coeffs::master_iir_sets;

/// Four cascaded stereo sections with the firmware coefficient sets, run at twice the frame rate.
#[derive(Debug, Clone, Copy)]
pub(super) struct MasterIir {
    sections: [Biquad; 4],
}

impl MasterIir {
    pub(super) fn new() -> Self {
        let mut sections = [Biquad::identity(); 4];
        for (b, c) in sections.iter_mut().zip(master_iir_sets()) {
            b.c = c;
        }
        Self { sections }
    }

    /// One frame through the four sections (one step at their own rate).
    #[inline]
    pub(super) fn sections(&mut self, mut v: [f32; 2]) -> [f32; 2] {
        for (ch, x) in v.iter_mut().enumerate() {
            for s in &mut self.sections {
                *x = s.process(ch, *x);
            }
        }
        v
    }

    /// One frame in, the two interpolated frames out (allocation free).
    #[inline]
    fn interpolate(&mut self, frame: [f32; 2]) -> [[f32; 2]; 2] {
        let first = self.sections([2.0 * frame[0], 2.0 * frame[1]]);
        [first, self.sections([0.0; 2])]
    }

    /// One stereo frame at the host rate: the first of the two interpolated frames.
    #[inline]
    pub(super) fn process_frame(&mut self, frame: [f32; 2]) -> [f32; 2] {
        self.interpolate(frame)[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Amplitude (RMS times root 2) of the last half of a sine at `f` Hz and 48 kHz through the host-rate path.
    fn amplitude(f: f32) -> f32 {
        let mut iir = MasterIir::new();
        let sum: f32 = (0..4000)
            .map(|n| {
                let x = (std::f32::consts::TAU * f / 48_000.0 * n as f32).sin();
                iir.process_frame([x, x])[0].powi(2)
            })
            .skip(2000)
            .sum();
        (sum / 1000.0).sqrt()
    }

    #[test]
    fn dc_and_the_audio_band_pass_at_unity_gain() {
        let mut iir = MasterIir::new();
        let mut y = [0.0; 2];
        for _ in 0..2000 {
            y = iir.process_frame([0.5, -0.25]);
        }
        assert!((y[0] - 0.5).abs() < 2e-3 && (y[1] + 0.25).abs() < 1e-3);
        // as a 1x filter these words would leave 0.24 at 12 kHz and nothing at 16 kHz
        for f in [1_000.0, 12_000.0, 16_000.0] {
            let p = amplitude(f);
            assert!((p - 1.0).abs() < 0.02, "{f} Hz: {p}");
        }
    }

    #[test]
    fn both_phases_match_the_oracle_output() {
        // `fx_input_path.py ... interp`: accumulator +-0.24959 per frame and a constant 0.24959
        let a = 0.249_59_f32;
        for (step, want) in [(-1.0, [0.109_97, 0.046_26]), (1.0, [0.249_98, 0.249_19])] {
            let mut iir = MasterIir::new();
            let mut x = a;
            let mut out = [[0.0; 2]; 2];
            for _ in 0..2000 {
                out = iir.interpolate([x, x]);
                x *= step;
            }
            for (got, want) in out.iter().zip(want) {
                assert!((got[0].abs() - want).abs() < 2e-5, "{} vs {want}", got[0]);
            }
        }
    }
}
