//! Audible-impact metrics of the firmware-parity audit (`docs/research/firmware-parity-audit.md`):
//! the six bands of `tools/video_ref.py` (`SPECTRAL_BANDS`, the hardware-clip comparison), RMS,
//! peak, spectral centroid and output health (non-finite samples, samples at or above 0 dBFS).
//! Offline tooling: allocates freely.
//!
//! Conventions (tool conventions, ASSUMED; identical for every render, so only differences
//! between two renders carry meaning): level is `20 log10(rms)` of the mono mean `(L + R) / 2`;
//! a band is its share of the Hann periodogram power in dB re the 20 Hz..20 kHz total; the
//! centroid is the power-weighted mean frequency over the same range.

use crate::band_response::fft;

/// Band edges in Hz: sub, low, mid, presence, brilliance, air (the `video_ref.py` bands).
pub const BANDS_HZ: [f64; 7] = [20.0, 120.0, 400.0, 1_500.0, 3_000.0, 8_000.0, 20_000.0];
/// Band names, same order as [`BANDS_HZ`] windows.
pub const BAND_NAMES: [&str; 6] = ["sub", "low", "mid", "presence", "brilliance", "air"];
/// Magnitude from which a sample counts as clipped at full scale (the clamp writes exactly 1.0).
/// ASSUMED: a tool convention, one part in 10^5 below 1.0 to absorb float rounding.
pub const FULL_SCALE: f32 = 0.99999;
/// Floor of an empty band in dB. ASSUMED: far below any band that carries a note.
pub const BAND_FLOOR_DB: f64 = -90.0;
/// Frames analysed per render at 48 kHz (2.73 s); scaled with the sample rate so every rate sees
/// the same duration. ASSUMED: a tool convention, long enough for attack, decay and the FX.
pub const ANALYSIS_SECONDS: f64 = 131_072.0 / 48_000.0;

/// Metrics of one stereo render.
#[derive(Debug, Clone, PartialEq)]
pub struct Metrics {
    /// RMS level of the mono mean in dB (floored at -200).
    pub rms_db: f64,
    /// Highest absolute sample over both channels in dBFS (floored at -200).
    pub peak_db: f64,
    /// Spectral centroid of the mono mean in Hz, `None` when silent.
    pub centroid_hz: Option<f64>,
    /// Band shares in dB re the total, order of [`BAND_NAMES`].
    pub bands_db: [f64; 6],
    /// Samples (both channels) that are NaN or infinite.
    pub non_finite: usize,
    /// Samples (both channels) with `|x| > 1.0`, i.e. above 0 dBFS.
    pub over_0dbfs: usize,
    /// Samples (both channels) with `|x| >= FULL_SCALE`: the output is clamped at 1.0 (the master
    /// stage's hard limit), so a clipped render shows here and never in `over_0dbfs`.
    pub at_full_scale: usize,
}

fn to_db(x: f64) -> f64 {
    if x > 1e-10 {
        20.0 * x.log10()
    } else {
        -200.0
    }
}

/// Metrics of a stereo render at `rate` Hz. Only the first [`ANALYSIS_SECONDS`] enter the level
/// and spectrum; health counts the whole render.
pub fn measure(left: &[f32], right: &[f32], rate: f64) -> Metrics {
    let non_finite = left.iter().chain(right).filter(|v| !v.is_finite()).count();
    let over_0dbfs = left
        .iter()
        .chain(right)
        .filter(|v| v.is_finite() && v.abs() > 1.0)
        .count();
    let at_full_scale = left
        .iter()
        .chain(right)
        .filter(|v| v.is_finite() && v.abs() >= FULL_SCALE)
        .count();
    let peak = left
        .iter()
        .chain(right)
        .filter(|v| v.is_finite())
        .fold(0.0f64, |m, v| m.max(f64::from(v.abs())));
    let n = ((ANALYSIS_SECONDS * rate) as usize).min(left.len().min(right.len()));
    let mono: Vec<f32> = (0..n)
        .map(|i| {
            let s = 0.5 * (left[i] + right[i]);
            if s.is_finite() {
                s
            } else {
                0.0
            }
        })
        .collect();
    let rms = (mono.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / n.max(1) as f64).sqrt();
    let mut m = Metrics {
        rms_db: to_db(rms),
        peak_db: to_db(peak),
        centroid_hz: None,
        bands_db: [BAND_FLOOR_DB; 6],
        non_finite,
        over_0dbfs,
        at_full_scale,
    };
    if n < 2 {
        return m;
    }
    let p = padded_power_spectrum(&mono);
    let bin_hz = rate / (2 * p.len()) as f64;
    let (mut total, mut weighted, mut bands) = (0.0f64, 0.0f64, [0.0f64; 6]);
    for (k, pw) in p.iter().enumerate() {
        let f = k as f64 * bin_hz;
        if !(BANDS_HZ[0]..BANDS_HZ[6]).contains(&f) {
            continue;
        }
        total += pw;
        weighted += pw * f;
        if let Some(b) = (0..6).find(|&b| f < BANDS_HZ[b + 1]) {
            bands[b] += pw;
        }
    }
    if total > 0.0 && rms >= 1e-9 {
        m.centroid_hz = Some(weighted / total);
        m.bands_db = bands.map(|b| {
            if b <= 0.0 {
                BAND_FLOOR_DB
            } else {
                (10.0 * (b / total).log10()).max(BAND_FLOOR_DB)
            }
        });
    }
    m
}

/// Hann periodogram of all of `x`, zero-padded to the next power of two (`n/2` bins). The window
/// spans the whole analysed duration at every rate: truncating to a power of two would analyse
/// 1.49 s at 44.1 kHz but 2.73 s at 48 and 96 kHz, so the rates would see different parts of a note.
fn padded_power_spectrum(x: &[f32]) -> Vec<f64> {
    let n = x.len();
    let m = n.next_power_of_two();
    let mut buf: Vec<(f64, f64)> = vec![(0.0, 0.0); m];
    for (i, v) in x.iter().enumerate() {
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
        buf[i].0 = f64::from(*v) * w;
    }
    fft(&mut buf);
    buf[..m / 2].iter().map(|(r, i)| r * r + i * i).collect()
}

/// RMS change in dB from `base` to `var`, also when one render is silent (no centroid, so no
/// [`deltas`]): an audible render that falls silent still reports its level loss.
pub fn rms_delta_db(base: &Metrics, var: &Metrics) -> f64 {
    var.rms_db - base.rms_db
}

/// Change from `base` to `var` that the ranking counts: RMS in dB, centroid in Hz and the largest
/// absolute band delta in dB (`None` when either render is silent).
pub fn deltas(base: &Metrics, var: &Metrics) -> Option<Deltas> {
    let (cb, cv) = (base.centroid_hz?, var.centroid_hz?);
    let bands: [f64; 6] = std::array::from_fn(|i| var.bands_db[i] - base.bands_db[i]);
    Some(Deltas {
        rms_db: var.rms_db - base.rms_db,
        centroid_hz: cv - cb,
        bands_db: bands,
        max_band_db: bands.iter().fold(0.0f64, |m, d| m.max(d.abs())),
    })
}

/// Difference of two [`Metrics`] (`var - base`).
#[derive(Debug, Clone, PartialEq)]
pub struct Deltas {
    /// RMS change in dB.
    pub rms_db: f64,
    /// Centroid change in Hz.
    pub centroid_hz: f64,
    /// Per-band change in dB.
    pub bands_db: [f64; 6],
    /// Largest absolute band change in dB.
    pub max_band_db: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f64, n: usize, amp: f32, rate: f64) -> Vec<f32> {
        (0..n)
            .map(|i| amp * (std::f64::consts::TAU * freq * i as f64 / rate).sin() as f32)
            .collect()
    }

    #[test]
    fn sine_lands_in_its_band_with_its_level() {
        let x = sine(1_000.0, 131_072, 0.5, 48_000.0);
        let m = measure(&x, &x, 48_000.0);
        assert!((m.rms_db - 20.0 * (0.5f64 / 2f64.sqrt()).log10()).abs() < 0.05);
        assert!(m.bands_db[2] > -0.1, "{:?}", m.bands_db);
        assert!((m.centroid_hz.unwrap() - 1_000.0).abs() < 20.0);
        assert_eq!((m.non_finite, m.over_0dbfs), (0, 0));
    }

    #[test]
    fn the_spectrum_window_spans_the_whole_duration_at_every_rate() {
        // A tone that stops at 1.6 s of a 2.73 s analysis: a window cut to a power of two at
        // 44.1 kHz (1.49 s) would not see the change that the 48 kHz window sees.
        let render = |rate: f64| {
            let n = (ANALYSIS_SECONDS * rate) as usize;
            let stop = (1.6 * rate) as usize;
            let x: Vec<f32> = (0..n)
                .map(|i| {
                    let f = if i < stop { 500.0 } else { 6_000.0 };
                    0.3 * (std::f64::consts::TAU * f * i as f64 / rate).sin() as f32
                })
                .collect();
            measure(&x, &x, rate)
        };
        let (a, b) = (render(48_000.0), render(44_100.0));
        let (ca, cb) = (a.centroid_hz.unwrap(), b.centroid_hz.unwrap());
        assert!((ca - cb).abs() < 150.0, "centroid {ca} vs {cb}");
        assert!(
            (a.bands_db[4] - b.bands_db[4]).abs() < 1.0,
            "{:?} {:?}",
            a.bands_db,
            b.bands_db
        );
    }

    #[test]
    fn a_silent_comparison_keeps_its_level_loss() {
        let loud = measure(&vec![0.3f32; 4096], &vec![0.3f32; 4096], 48_000.0);
        let silent = measure(&vec![0.0f32; 4096], &vec![0.0f32; 4096], 48_000.0);
        assert!(deltas(&loud, &silent).is_none());
        assert!(rms_delta_db(&loud, &silent) < -100.0);
    }

    #[test]
    fn health_counts_non_finite_and_clipped_samples() {
        let mut l = vec![0.1f32; 4096];
        l[3] = f32::NAN;
        l[9] = 1.5;
        l[10] = -2.0;
        let m = measure(&l, &vec![0.0; 4096], 48_000.0);
        assert_eq!(m.non_finite, 1);
        assert_eq!(m.over_0dbfs, 2);
        assert_eq!(
            m.at_full_scale, 2,
            "the over-range samples are at or above full scale"
        );
        assert!((m.peak_db - 20.0 * 2.0f64.log10()).abs() < 0.01);
    }

    #[test]
    fn a_clamped_render_counts_at_full_scale_not_over() {
        let mut l = vec![0.2f32; 2048];
        l[5] = 1.0;
        l[6] = -1.0;
        let m = measure(&l, &l, 48_000.0);
        assert_eq!((m.over_0dbfs, m.at_full_scale), (0, 4));
    }

    #[test]
    fn silence_has_no_centroid_and_no_deltas() {
        let s = measure(&vec![0.0; 8192], &vec![0.0; 8192], 48_000.0);
        assert!(s.centroid_hz.is_none());
        let x = sine(440.0, 8192, 0.3, 48_000.0);
        let t = measure(&x, &x, 48_000.0);
        assert!(deltas(&s, &t).is_none());
    }

    #[test]
    fn deltas_of_a_louder_higher_tone() {
        let a = sine(300.0, 65_536, 0.1, 48_000.0);
        let b = sine(2_000.0, 65_536, 0.2, 48_000.0);
        let d = deltas(&measure(&a, &a, 48_000.0), &measure(&b, &b, 48_000.0)).unwrap();
        assert!((d.rms_db - 6.02).abs() < 0.1, "{}", d.rms_db);
        assert!((d.centroid_hz - 1_700.0).abs() < 60.0, "{}", d.centroid_hz);
        assert!(d.max_band_db > 30.0);
    }

    #[test]
    fn analysis_window_scales_with_the_sample_rate() {
        let x = sine(1_000.0, 96_000 * 4, 0.4, 96_000.0);
        let m = measure(&x, &x, 96_000.0);
        assert!((m.centroid_hz.unwrap() - 1_000.0).abs() < 30.0);
    }
}
