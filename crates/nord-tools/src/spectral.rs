//! Spectral centroid of a rendered signal for the A/B sweeps (`lfo_law_sweep`). Offline tooling only.

/// Number of log-spaced analysis frequencies.
const BINS: usize = 96;
/// Lowest and highest analysis frequency in Hz.
const F_LO: f32 = 50.0;
const F_HI: f32 = 16_000.0;

/// Power-weighted spectral centroid in Hz of `x` at sample rate `fs`, from a Goertzel bank on
/// `BINS` log-spaced frequencies (each power weighted by its bin width, so a flat spectrum does
/// not bias toward the low bins). Returns 0.0 for a silent signal.
///
/// ASSUMED: a coarse brightness index for before/after comparison, not a calibrated measurement.
pub fn centroid_hz(x: &[f32], fs: f32) -> f32 {
    let ratio = (F_HI / F_LO).powf(1.0 / (BINS as f32 - 1.0));
    let (mut num, mut den) = (0.0f64, 0.0f64);
    for k in 0..BINS {
        let f = F_LO * ratio.powi(k as i32);
        let w = 2.0 * (2.0 * std::f32::consts::PI * f / fs).cos();
        let (mut s1, mut s2) = (0.0f64, 0.0f64);
        for &v in x {
            let s0 = f64::from(v) + f64::from(w) * s1 - s2;
            s2 = s1;
            s1 = s0;
        }
        let p = s1 * s1 + s2 * s2 - f64::from(w) * s1 * s2;
        let width = f64::from(f) * f64::from(ratio - 1.0);
        num += p * width * f64::from(f);
        den += p * width;
    }
    if den <= 0.0 {
        0.0
    } else {
        (num / den) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, fs: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * f * i as f32 / fs).sin())
            .collect()
    }

    #[test]
    fn centroid_of_a_sine_is_its_frequency() {
        let c = centroid_hz(&sine(1000.0, 48_000.0, 24_000), 48_000.0);
        assert!((c - 1000.0).abs() < 60.0, "{c}");
    }

    #[test]
    fn brighter_signal_has_a_higher_centroid_and_silence_is_zero() {
        let lo = centroid_hz(&sine(300.0, 48_000.0, 24_000), 48_000.0);
        let hi = centroid_hz(&sine(3000.0, 48_000.0, 24_000), 48_000.0);
        assert!(hi > 5.0 * lo);
        assert_eq!(centroid_hz(&[0.0; 1000], 48_000.0), 0.0);
    }
}
