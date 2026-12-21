//! Audio metrics for comparing reverb renders (LLE, firmware oracle, native FDN, hardware):
//! per-band RT60, early reflection times, spectral flatness, wet-vs-dry level, and stereo width.
//! Nothing here reads firmware or audio files.

use crate::band_response::power_spectrum;
use crate::reverb_measure::{energy, first_echo, rt60_bands, t60};

/// One row of measured reverb characteristics for a stereo signal.
#[derive(Debug, Clone, PartialEq)]
pub struct ReverbMetrics {
    pub t60_s: f64,
    pub rt60_bands_s: Vec<f64>,
    pub first_echo_ms: f64,
    pub early_peaks_ms: Vec<f64>,
    pub spectral_flatness: f64,
    pub wet_vs_dry_db: f64,
    pub stereo_width: f64,
    pub lr_corr: f64,
    pub rms_db: f64,
    pub peak_db: f64,
}

/// RMS of a slice in dBFS (`-200.0` when silent).
pub fn rms_db(x: &[f32]) -> f64 {
    if x.is_empty() {
        return -200.0;
    }
    let ms = energy(x) / x.len() as f64;
    if ms <= 1e-20 {
        -200.0
    } else {
        10.0 * ms.log10()
    }
}

/// Peak magnitude of a slice in dBFS (`-200.0` when silent).
pub fn peak_db(x: &[f32]) -> f64 {
    let p = x.iter().fold(0.0f64, |m, v| m.max(f64::from(v.abs())));
    if p <= 1e-10 {
        -200.0
    } else {
        20.0 * p.log10()
    }
}

/// Wiener entropy (spectral flatness = geometric mean / arithmetic mean) in `[0, 1]`.
/// White noise approaches 1.0; a pure tone approaches 0.0.
pub fn spectral_flatness(x: &[f32]) -> f64 {
    let p = power_spectrum(x);
    let n = p.len();
    if n == 0 {
        return 0.0;
    }
    let eps = 1e-30;
    let sum_lin: f64 = p.iter().map(|&v| v.max(eps)).sum();
    let sum_log: f64 = p.iter().map(|&v| v.max(eps).ln()).sum();
    let arith = sum_lin / n as f64;
    if arith <= eps {
        return 0.0;
    }
    ((sum_log / n as f64).exp() / arith).clamp(0.0, 1.0)
}

/// Stereo width as `side_rms / mid_rms` (0 = mono, 1 = fully decorrelated, >1 = wide/out-of-phase)
/// and Pearson correlation between left and right channels.
pub fn stereo_metrics(left: &[f32], right: &[f32]) -> (f64, f64) {
    let n = left.len().min(right.len());
    if n == 0 {
        return (0.0, 1.0);
    }
    let (mut mid2, mut side2, mut ll, mut rr, mut lr) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for i in 0..n {
        let l = f64::from(left[i]);
        let r = f64::from(right[i]);
        let m = 0.5 * (l + r);
        let s = 0.5 * (l - r);
        mid2 += m * m;
        side2 += s * s;
        ll += l * l;
        rr += r * r;
        lr += l * r;
    }
    let width = if mid2 <= 1e-20 {
        0.0
    } else {
        (side2 / mid2).sqrt()
    };
    let corr = if ll <= 1e-20 || rr <= 1e-20 {
        1.0
    } else {
        (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0)
    };
    (width, corr)
}

/// Up to `max_peaks` local maxima in `|x|` spaced by at least `min_gap_ms`, above `frac * peak`,
/// returned in milliseconds from index 0.
pub fn early_peaks_ms(
    x: &[f32],
    rate: f64,
    frac: f32,
    min_gap_ms: f64,
    max_peaks: usize,
) -> Vec<f64> {
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak <= 1e-10 {
        return Vec::new();
    }
    let thresh = frac * peak;
    let min_gap = (min_gap_ms * rate / 1000.0).round() as usize;
    let mut peaks = Vec::new();
    let mut last = usize::MAX;
    for i in 1..x.len().saturating_sub(1) {
        let a = x[i].abs();
        if a >= thresh
            && a >= x[i - 1].abs()
            && a >= x[i + 1].abs()
            && (last == usize::MAX || i.saturating_sub(last) >= min_gap)
        {
            peaks.push(i as f64 / rate * 1000.0);
            last = i;
            if peaks.len() >= max_peaks {
                break;
            }
        }
    }
    peaks
}

/// Measures a stereo reverb response `(left, right)` relative to optional `dry_left` energy
/// (skipping the first `skip` frames for the tail metrics of an impulse response). When
/// `dry_left` is `None`, `wet_vs_dry_db` is `f64::NAN` (omitted in formatted output).
pub fn measure_reverb(
    left: &[f32],
    right: &[f32],
    dry_left: Option<&[f32]>,
    rate: f64,
    skip: usize,
) -> ReverbMetrics {
    let tail_l = left.get(skip..).unwrap_or(&[]);
    let tail_r = right.get(skip..).unwrap_or(&[]);
    let wet_e = energy(tail_l);
    let wet_vs_dry_db = match dry_left {
        Some(dry) => {
            let dry_e = energy(dry).max(1e-20);
            if wet_e <= 1e-20 {
                -200.0
            } else {
                10.0 * (wet_e / dry_e).log10()
            }
        }
        None => f64::NAN,
    };
    let echo_ms = first_echo(tail_l, 0.05) as f64 / rate * 1000.0 + (skip as f64 / rate * 1000.0);
    let (stereo_width, lr_corr) = stereo_metrics(tail_l, tail_r);
    let flat_win = tail_l.len().min(1 << 16);
    ReverbMetrics {
        t60_s: t60(tail_l, rate),
        rt60_bands_s: rt60_bands(tail_l, rate),
        first_echo_ms: echo_ms,
        early_peaks_ms: early_peaks_ms(tail_l, rate, 0.15, 5.0, 5),
        spectral_flatness: spectral_flatness(&tail_l[..flat_win]),
        wet_vs_dry_db,
        stereo_width,
        lr_corr,
        rms_db: rms_db(tail_l),
        peak_db: peak_db(tail_l),
    }
}

/// Deterministic white noise burst of `burst_len` samples followed by silence to `total_len`.
pub fn noise_burst(total_len: usize, burst_len: usize, seed: u32, amp: f32) -> Vec<f32> {
    let mut s = seed;
    (0..total_len)
        .map(|i| {
            if i < burst_len {
                s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                ((s >> 8) as f32 / (1u32 << 23) as f32 - 1.0) * amp
            } else {
                0.0
            }
        })
        .collect()
}

/// Deterministic held C-major triad (C4, E4, G4) of `hold_len` samples with a short fade.
pub fn held_chord(total_len: usize, hold_len: usize, rate: f64, amp: f32) -> Vec<f32> {
    let freqs = [261.625_6, 329.627_6, 391.995_4];
    let fade = (0.01 * rate).round() as usize;
    (0..total_len)
        .map(|i| {
            if i >= hold_len {
                return 0.0;
            }
            let env = if i < fade {
                i as f64 / fade.max(1) as f64
            } else if i + fade > hold_len {
                (hold_len - i) as f64 / fade.max(1) as f64
            } else {
                1.0
            };
            let s: f64 = freqs
                .iter()
                .map(|f| (std::f64::consts::TAU * f * i as f64 / rate).sin())
                .sum::<f64>()
                / 3.0;
            (s * env) as f32 * amp
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spectral_flatness_separates_noise_from_tone() {
        let n = noise_burst(16_384, 16_384, 42, 0.2);
        let t: Vec<f32> = (0..16_384)
            .map(|i| 0.2 * (std::f64::consts::TAU * 440.0 * i as f64 / 48_000.0).sin() as f32)
            .collect();
        let fn_ = spectral_flatness(&n);
        let ft = spectral_flatness(&t);
        assert!(fn_ > 0.4, "noise flatness {fn_}");
        assert!(ft < 0.01, "tone flatness {ft}");
    }

    #[test]
    fn stereo_metrics_report_mono_and_wide() {
        let x = noise_burst(4096, 4096, 7, 0.5);
        let (w_mono, c_mono) = stereo_metrics(&x, &x);
        assert!(w_mono < 1e-6 && (c_mono - 1.0).abs() < 1e-6);
        let neg: Vec<f32> = x.iter().map(|v| -v).collect();
        let (_, c_inv) = stereo_metrics(&x, &neg);
        assert!((c_inv + 1.0).abs() < 1e-6);
        let y = noise_burst(4096, 4096, 99, 0.5);
        let (w_uncorr, c_uncorr) = stereo_metrics(&x, &y);
        assert!(w_uncorr > 0.8 && w_uncorr < 1.2 && c_uncorr.abs() < 0.15);
    }

    #[test]
    fn early_peaks_finds_spaced_impulses() {
        let mut x = vec![0.0f32; 4800];
        x[480] = 1.0; // 10 ms
        x[482] = 0.8; // ignored (within 5 ms)
        x[1440] = 0.5; // 30 ms
        let p = early_peaks_ms(&x, 48_000.0, 0.2, 5.0, 4);
        assert_eq!(p.len(), 2);
        assert!((p[0] - 10.0).abs() < 0.1 && (p[1] - 30.0).abs() < 0.1);
    }

    #[test]
    fn held_chord_and_noise_burst_stop_after_gate() {
        let c = held_chord(4800, 2400, 48_000.0, 0.5);
        assert!(c[2400..].iter().all(|&v| v == 0.0));
        assert!(c[..2400].iter().any(|&v| v.abs() > 0.1));
        let b = noise_burst(4800, 1200, 1, 0.5);
        assert!(b[1200..].iter().all(|&v| v == 0.0));
        assert!(rms_db(&b[..1200]) > -20.0);
    }
}
