//! Stimulus generation and spectral/envelope measurement helpers for `leslie_amp_compare`.

use nord_tools::leslie_probe::{am_depth, block_rms, envelope_peak, BLOCK};
use std::f64::consts::TAU;

pub const BANDS: [(&str, f64, f64); 5] = [
    ("sub", 20.0, 100.0),
    ("low", 100.0, 400.0),
    ("mid", 400.0, 2000.0),
    ("pres", 2000.0, 8000.0),
    ("bril", 8000.0, 16000.0),
];

/// ASSUMED: synthetic held C3+G3+C4+E4+G4 chord harmonic weights (16' to 1' plus upper partials
/// 12x/16x/24x). Chosen so the 2..16 kHz bands carry steady energy for direct filter comparison
/// without organ key-click transients; does not represent a specific factory drawbar registration.
const CHORD_HARMONICS: [(f64, f64); 12] = [
    (0.5, 0.25),
    (1.0, 0.30),
    (1.5, 0.14),
    (2.0, 0.22),
    (3.0, 0.12),
    (4.0, 0.14),
    (5.0, 0.08),
    (6.0, 0.07),
    (8.0, 0.09),
    (12.0, 0.05),
    (16.0, 0.04),
    (24.0, 0.03),
];

/// ASSUMED: peak-limiting input scale for [`build_chord`] (~-12.8 dBFS peak, -22.8 dBFS RMS).
/// Chosen to keep the chord well below digital clipping through the uncompensated drive stages
/// (`fx_to_rotary_d05` peaks at -4.66 dBFS, `nat_rot_fast_d05` at -4.47 dBFS).
const CHORD_INPUT_NORM: f64 = 0.07;

/// Held organ chord (C3+G3+C4+E4+G4) with rich tonewheel harmonics up to ~10 kHz.
pub fn build_chord(n: usize, fs: f64) -> Vec<f32> {
    let notes = [130.8128, 196.0, 261.6256, 329.6276, 392.0];
    let mut x = vec![0.0f32; n];
    for (i, out) in x.iter_mut().enumerate() {
        let t = i as f64 / fs;
        let mut s = 0.0f64;
        for &f0 in &notes {
            for &(m, a) in &CHORD_HARMONICS {
                let f = f0 * m;
                if f < fs * 0.45 {
                    s += a * (TAU * f * t).sin();
                }
            }
        }
        *out = (s * CHORD_INPUT_NORM) as f32;
    }
    x
}

pub fn db(v: f64) -> f64 {
    20.0 * (v.max(1e-12)).log10()
}

pub fn rms_f64(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

pub fn stereo_width(l: &[f32], r: &[f32]) -> f64 {
    let diff: f64 = l
        .iter()
        .zip(r)
        .map(|(a, b)| f64::from((*a - *b).abs()))
        .sum();
    let sum: f64 = l
        .iter()
        .zip(r)
        .map(|(a, b)| f64::from(a.abs() + b.abs()))
        .sum();
    if sum > 0.0 {
        diff / sum
    } else {
        0.0
    }
}

/// Real FFT-free Hann-windowed power spectrum by DFT bin summation on up to 8192 samples.
pub fn band_energies_db(x: &[f32], fs: f64) -> [f64; 5] {
    let n = x.len().min(8192);
    let win: Vec<f64> = (0..n)
        .map(|i| 0.5 * (1.0 - (TAU * i as f64 / n as f64).cos()))
        .collect();
    let wnorm: f64 = win.iter().map(|w| w * w).sum();
    let mut e = [0.0f64; 5];
    let df = fs / n as f64;
    let k_max = (16000.0 / df).floor() as usize;
    for k in 1..=k_max {
        let freq = k as f64 * df;
        let band = BANDS
            .iter()
            .position(|&(_, lo, hi)| freq >= lo && freq < hi);
        let Some(bi) = band else { continue };
        let step = TAU * k as f64 / n as f64;
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, (&s, &w)) in x[..n].iter().zip(&win).enumerate() {
            let v = f64::from(s) * w;
            let ph = step * i as f64;
            re += v * ph.cos();
            im -= v * ph.sin();
        }
        e[bi] += 2.0 * (re * re + im * im) / (wnorm * n as f64);
    }
    e.map(|v| 10.0 * v.max(1e-24).log10())
}

pub struct Metrics {
    pub name: &'static str,
    pub rms_db: f64,
    pub peak_db: f64,
    pub width: f64,
    pub bands_db: [f64; 5],
    /// Percentile AM depth `(p95 - p5) / (p95 + p5)` via `leslie_probe::am_depth`.
    pub am_l: f64,
    pub rate_l: f64,
    /// Full envelope peak-to-peak swing `20 * log10(max / min)` (dB).
    pub p2p_db_l: f64,
}

pub fn measure(name: &'static str, l: &[f32], r: &[f32], fs: f64) -> Metrics {
    let n = l.len();
    let mono: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (*a + *b)).collect();
    let rms_db = db(rms_f64(&mono));
    let peak = mono.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    let env = block_rms(l);
    let env_fs = fs / BLOCK as f64;
    let (rate_l, _) = envelope_peak(&env, env_fs, 0.3, 18.0);
    let emin = env.iter().copied().fold(f64::INFINITY, f64::min).max(1e-12);
    let emax = env.iter().copied().fold(0.0f64, f64::max).max(1e-12);
    let bands_db = band_energies_db(&mono[n / 2..], fs);
    Metrics {
        name,
        rms_db,
        peak_db: db(f64::from(peak)),
        width: stereo_width(l, r),
        bands_db,
        am_l: am_depth(&env),
        rate_l,
        p2p_db_l: 20.0 * (emax / emin).log10(),
    }
}

pub fn print_row(m: &Metrics) {
    println!(
        "{:<22} {:6.2} {:6.2} {:5.3} | {:6.1} {:6.1} {:6.1} {:6.1} {:6.1} | {:5.3} {:5.2} {:5.1}",
        m.name,
        m.rms_db,
        m.peak_db,
        m.width,
        m.bands_db[0],
        m.bands_db[1],
        m.bands_db[2],
        m.bands_db[3],
        m.bands_db[4],
        m.am_l,
        m.rate_l,
        m.p2p_db_l,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_tools::leslie_probe::FS_DSP;

    #[test]
    fn pure_sine_lands_in_its_expected_band() {
        for (freq, want_band) in [
            (60.0, 0),
            (220.0, 1),
            (1000.0, 2),
            (4000.0, 3),
            (10000.0, 4),
        ] {
            let x: Vec<f32> = (0..8192)
                .map(|i| (TAU * freq * i as f64 / FS_DSP).sin() as f32)
                .collect();
            let b = band_energies_db(&x, FS_DSP);
            for (bi, &val) in b.iter().enumerate() {
                if bi == want_band {
                    assert!(val > -15.0, "freq {freq} band {bi} too weak: {val:.1}");
                } else {
                    assert!(
                        val < b[want_band] - 30.0,
                        "freq {freq} leaked into band {bi}: {val:.1} vs {:.1}",
                        b[want_band]
                    );
                }
            }
        }
    }

    #[test]
    fn chord_and_band_measurement_are_finite_and_deterministic() {
        let a = build_chord(16384, FS_DSP);
        let b = build_chord(16384, FS_DSP);
        assert_eq!(a, b);
        assert!(a.iter().all(|v| v.is_finite()));
        let bands = band_energies_db(&a, FS_DSP);
        assert!(bands[1] > -30.0 && bands[3] > -42.0, "bands: {bands:?}");
    }
}
