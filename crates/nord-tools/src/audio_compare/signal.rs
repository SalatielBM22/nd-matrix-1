//! Input hygiene and elementary level maths shared by every `audio_compare` metric.
//!
//! All metrics run on `f64` copies of the samples after [`Signal::from_f32`] has replaced
//! non-finite values and denormals by zero, so a platform that flushes denormals and one that
//! does not give the same numbers.

/// Lowest dB value any metric reports. ASSUMED: tool convention (1e-6 amplitude, far below the
/// 16 bit quantisation step of 3e-5), chosen so silence never produces `-inf`.
pub const DB_FLOOR: f64 = -120.0;

/// Highest dB value any metric reports. ASSUMED: symmetric to [`DB_FLOOR`], so a silent
/// reference against a sounding test never produces `+inf`.
pub const DB_CEIL: f64 = 120.0;

/// Amplitude at or below which a channel counts as silent (`10^(DB_FLOOR / 20)`).
/// ASSUMED: tool convention, equal to [`DB_FLOOR`].
pub const SILENCE_AMP: f64 = 1e-6;

/// Magnitude from which a sample counts as clipped (one 16 bit step below full scale).
/// ASSUMED: tool convention; an f32 render pinned at +-1.0 and an i16 file at +-32767 both count.
pub const CLIP_LEVEL: f64 = 1.0 - 1.0 / 32768.0;

/// Amplitude to dB, clamped to `[DB_FLOOR, DB_CEIL]`; non-finite and tiny inputs read the floor.
pub fn amp_db(x: f64) -> f64 {
    if x > SILENCE_AMP {
        (20.0 * x.log10()).clamp(DB_FLOOR, DB_CEIL)
    } else {
        DB_FLOOR
    }
}

/// Power (mean square) to dB with the same clamping as [`amp_db`].
pub fn power_db(p: f64) -> f64 {
    amp_db(p.max(0.0).sqrt())
}

/// Root mean square of `x` (0 for an empty slice), summed sequentially in `f64`.
pub fn rms(x: &[f64]) -> f64 {
    if x.is_empty() {
        return 0.0;
    }
    (x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt()
}

/// Largest absolute value of `x` (0 for an empty slice).
pub fn peak(x: &[f64]) -> f64 {
    x.iter().fold(0.0, |m, v| m.max(v.abs()))
}

/// Rounds to `decimals` places and turns `-0.0` into `0.0` (stable text and JSON output).
pub fn round_to(x: f64, decimals: i32) -> f64 {
    let s = 10f64.powi(decimals);
    (x * s).round() / s + 0.0
}

/// A decoded render with sanitised samples and the hygiene counters of the original data.
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    /// Sample rate in Hz.
    pub rate: u32,
    /// One vector per channel, all of the same length.
    pub channels: Vec<Vec<f64>>,
    /// Samples that were NaN or infinite (replaced by 0).
    pub nonfinite: u64,
    /// Non-zero samples below `f32::MIN_POSITIVE` (replaced by 0).
    pub denormals: u64,
    /// Samples at or above [`CLIP_LEVEL`] in magnitude.
    pub clipped: u64,
}

impl Signal {
    /// Sanitises per-channel `f32` samples.
    pub fn from_f32(channels: &[Vec<f32>], rate: u32) -> Self {
        let (mut nonfinite, mut denormals, mut clipped) = (0u64, 0u64, 0u64);
        let channels = channels
            .iter()
            .map(|c| {
                c.iter()
                    .map(|&v| {
                        if !v.is_finite() {
                            nonfinite += 1;
                            0.0
                        } else if v != 0.0 && v.abs() < f32::MIN_POSITIVE {
                            denormals += 1;
                            0.0
                        } else {
                            if f64::from(v).abs() >= CLIP_LEVEL {
                                clipped += 1;
                            }
                            f64::from(v)
                        }
                    })
                    .collect()
            })
            .collect();
        Self {
            rate,
            channels,
            nonfinite,
            denormals,
            clipped,
        }
    }

    /// Frames per channel.
    pub fn frames(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    /// Mean of the channels, frame by frame (channel order fixed, so the sum is deterministic).
    pub fn mono(&self) -> Vec<f64> {
        let n = self.channels.len().max(1) as f64;
        (0..self.frames())
            .map(|i| self.channels.iter().map(|c| c[i]).sum::<f64>() / n)
            .collect()
    }

    /// True when every channel peaks at or below [`SILENCE_AMP`] (an empty signal is silent).
    pub fn is_silent(&self) -> bool {
        self.channels.iter().all(|c| peak(c) <= SILENCE_AMP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amp_db_is_finite_and_clamped_for_every_input() {
        assert_eq!(amp_db(0.0), DB_FLOOR);
        assert_eq!(amp_db(f64::NAN), DB_FLOOR);
        assert_eq!(amp_db(f64::INFINITY), DB_CEIL);
        assert!((amp_db(1.0)).abs() < 1e-12);
        assert!((amp_db(0.5) + 6.0206).abs() < 1e-3);
        assert_eq!(power_db(-1.0), DB_FLOOR);
        assert!((power_db(0.25) + 6.0206).abs() < 1e-3);
    }

    #[test]
    fn rms_peak_and_rounding() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[3.0, -3.0]) - 3.0).abs() < 1e-12);
        assert_eq!(peak(&[0.5, -0.75, 0.25]), 0.75);
        assert_eq!(round_to(-0.0001, 3).to_bits(), 0.0f64.to_bits());
        assert_eq!(round_to(1.23456, 2), 1.23);
    }

    #[test]
    fn sanitising_counts_and_replaces_bad_samples() {
        let denormal = f32::MIN_POSITIVE / 4.0;
        let s = Signal::from_f32(
            &[vec![0.5, f32::NAN, f32::INFINITY, denormal, 1.0, -1.0, 0.0]],
            48_000,
        );
        assert_eq!((s.nonfinite, s.denormals, s.clipped), (2, 1, 2));
        assert_eq!(s.channels[0][1..4], [0.0, 0.0, 0.0]);
        assert_eq!(s.frames(), 7);
    }

    #[test]
    fn mono_mix_and_silence_detection() {
        let s = Signal::from_f32(&[vec![1.0, 0.0], vec![0.0, 0.5]], 8_000);
        assert_eq!(s.mono(), vec![0.5, 0.25]);
        assert!(!s.is_silent());
        assert!(Signal::from_f32(&[vec![1e-7, 0.0]], 8_000).is_silent());
        assert!(Signal::from_f32(&[], 8_000).is_silent());
        assert_eq!(Signal::from_f32(&[], 8_000).frames(), 0);
    }
}
