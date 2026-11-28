//! Per-band spectral error: Welch-averaged power in octave or third-octave bands.
//!
//! Fixed analysis (no data-dependent sizes): FFT length [`FFT_SIZE`], periodic Hann window, hop
//! [`HOP`], frames that fit entirely in the signal (one zero-padded frame when it is shorter).
//! Band power is the sum of the one-sided mean-square spectrum over the bins whose centre
//! frequency lies in `[lo, hi)`, so a full-scale sine reads -3.01 dB in its band.

use super::signal::{power_db, DB_FLOOR};
use crate::band_response::fft;

/// FFT length. ASSUMED: tool convention (0.34 s at 48 kHz, 2.9 Hz bins: two or more bins in the
/// lowest third-octave band at 44.1 and 48 kHz).
pub const FFT_SIZE: usize = 16_384;

/// Hop between frames (50 % overlap). ASSUMED: textbook default for a Hann window.
pub const HOP: usize = FFT_SIZE / 2;

/// A band takes part in the statistics when either side is above this level (dB, mean square).
/// ASSUMED: tool convention, 30 dB above `DB_FLOOR`, below any audible band of a note render.
pub const SPECTRAL_FLOOR_DB: f64 = -90.0;

/// Band layout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandMode {
    /// Base-2 octaves centred on `1000 * 2^k` Hz, `k = -5..=4` (31.25 Hz to 16 kHz).
    Octave,
    /// Base-2 third octaves centred on `1000 * 2^(k/3)` Hz, `k = -15..=12`.
    Third,
}

impl BandMode {
    /// Parses `octave` or `third`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "octave" => Some(Self::Octave),
            "third" => Some(Self::Third),
            _ => None,
        }
    }

    /// Text form (inverse of [`BandMode::parse`]).
    pub fn name(self) -> &'static str {
        match self {
            Self::Octave => "octave",
            Self::Third => "third",
        }
    }

    /// `(centre, lo, hi)` in Hz for every band of the layout.
    pub fn edges(self) -> Vec<(f64, f64, f64)> {
        let (per_octave, ks): (f64, std::ops::RangeInclusive<i32>) = match self {
            Self::Octave => (1.0, -5..=4),
            Self::Third => (3.0, -15..=12),
        };
        ks.map(|k| {
            let c = 1000.0 * 2f64.powf(f64::from(k) / per_octave);
            let half = 2f64.powf(0.5 / per_octave);
            (c, c / half, c * half)
        })
        .collect()
    }
}

/// One band of the comparison.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// Centre frequency in Hz.
    pub centre_hz: f64,
    /// Lower edge (inclusive) in Hz.
    pub lo_hz: f64,
    /// Upper edge (exclusive) in Hz.
    pub hi_hz: f64,
    /// Reference band level in dB (mean square).
    pub ref_db: f64,
    /// Test band level in dB.
    pub test_db: f64,
    /// `test_db - ref_db`.
    pub diff_db: f64,
}

/// Spectral comparison of one aligned pair.
#[derive(Debug, Clone, PartialEq)]
pub struct SpectrumReport {
    /// Bands above the floor on at least one side, ascending in frequency.
    pub bands: Vec<Band>,
    /// Signed mean of `diff_db` over `bands` (0 when empty).
    pub mean_diff_db: f64,
    /// Mean of `|diff_db|` over `bands` (0 when empty).
    pub mean_abs_db: f64,
    /// Index into `bands` of the largest `|diff_db|` (lowest frequency on ties).
    pub worst: Option<usize>,
}

impl SpectrumReport {
    /// Largest `|diff_db|`, 0 when there is no band.
    pub fn worst_abs_db(&self) -> f64 {
        self.worst.map_or(0.0, |i| self.bands[i].diff_db.abs())
    }
}

/// Hann-windowed Welch mean of the one-sided mean-square spectrum: `FFT_SIZE / 2 + 1` bins.
pub fn mean_power(x: &[f64]) -> Vec<f64> {
    let w: Vec<f64> = (0..FFT_SIZE)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / FFT_SIZE as f64).cos())
        .collect();
    let w2: f64 = w.iter().map(|v| v * v).sum();
    let frames = if x.len() < FFT_SIZE {
        1
    } else {
        1 + (x.len() - FFT_SIZE) / HOP
    };
    let mut acc = vec![0.0; FFT_SIZE / 2 + 1];
    for f in 0..frames {
        let seg = &x[(f * HOP).min(x.len())..];
        let mut buf: Vec<(f64, f64)> = (0..FFT_SIZE)
            .map(|i| (seg.get(i).copied().unwrap_or(0.0) * w[i], 0.0))
            .collect();
        fft(&mut buf);
        for (k, a) in acc.iter_mut().enumerate() {
            let p = (buf[k].0 * buf[k].0 + buf[k].1 * buf[k].1) / (FFT_SIZE as f64 * w2);
            *a += if k == 0 || k == FFT_SIZE / 2 {
                p
            } else {
                2.0 * p
            };
        }
    }
    acc.iter().map(|v| v / frames as f64).collect()
}

/// Compares the band levels of two aligned signals at `rate` Hz.
pub fn compare(reference: &[f64], test: &[f64], rate: u32, mode: BandMode) -> SpectrumReport {
    let (pr, pt) = (mean_power(reference), mean_power(test));
    let bin_hz = f64::from(rate) / FFT_SIZE as f64;
    let mut bands = Vec::new();
    for (centre, lo, hi) in mode.edges() {
        let (mut sr, mut st, mut bins) = (0.0, 0.0, 0);
        for k in 1..=FFT_SIZE / 2 {
            let f = k as f64 * bin_hz;
            if f >= lo && f < hi {
                sr += pr[k];
                st += pt[k];
                bins += 1;
            }
        }
        let (a, b) = (power_db(sr), power_db(st));
        if bins > 0 && a.max(b) > SPECTRAL_FLOOR_DB {
            bands.push(Band {
                centre_hz: centre,
                lo_hz: lo,
                hi_hz: hi,
                ref_db: a,
                test_db: b,
                diff_db: b - a,
            });
        }
    }
    let n = bands.len().max(1) as f64;
    let worst = bands
        .iter()
        .enumerate()
        .fold(None, |best: Option<usize>, (i, b)| match best {
            Some(j) if bands[j].diff_db.abs() >= b.diff_db.abs() => Some(j),
            _ => Some(i),
        });
    SpectrumReport {
        mean_diff_db: bands.iter().map(|b| b.diff_db).sum::<f64>() / n,
        mean_abs_db: bands.iter().map(|b| b.diff_db.abs()).sum::<f64>() / n,
        bands,
        worst,
    }
}

/// Floor used for an empty band list in text output.
pub const EMPTY_DB: f64 = DB_FLOOR;

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize, rate: f64, hz: f64, amp: f64) -> Vec<f64> {
        (0..n)
            .map(|i| amp * (std::f64::consts::TAU * hz * i as f64 / rate).sin())
            .collect()
    }

    #[test]
    fn band_layouts_cover_the_audio_range_in_order() {
        let o = BandMode::Octave.edges();
        let t = BandMode::Third.edges();
        assert_eq!((o.len(), t.len()), (10, 28));
        assert!((o[5].0 - 1000.0).abs() < 1e-9 && (t[15].0 - 1000.0).abs() < 1e-9);
        for w in t.windows(2) {
            assert!((w[0].2 - w[1].1).abs() < 1e-6, "adjacent bands touch");
        }
        assert_eq!(BandMode::parse("third"), Some(BandMode::Third));
        assert_eq!(BandMode::Octave.name(), "octave");
        assert_eq!(BandMode::parse("x"), None);
    }

    #[test]
    fn a_full_scale_sine_reads_minus_3_db_in_its_band() {
        let x = sine(32_768, 48_000.0, 1_000.0, 1.0);
        let r = compare(&x, &x, 48_000, BandMode::Octave);
        let b = r
            .bands
            .iter()
            .find(|b| b.lo_hz < 1000.0 && b.hi_hz > 1000.0)
            .unwrap();
        assert!((b.ref_db + 3.01).abs() < 0.1, "{}", b.ref_db);
        assert_eq!((r.mean_abs_db, r.worst_abs_db()), (0.0, 0.0));
    }

    #[test]
    fn a_6_db_gain_shows_as_6_db_in_every_active_band() {
        let r = sine(32_768, 48_000.0, 1_000.0, 0.5);
        let t = sine(32_768, 48_000.0, 1_000.0, 0.25);
        let rep = compare(&r, &t, 48_000, BandMode::Third);
        assert!(!rep.bands.is_empty());
        assert!(
            (rep.mean_diff_db + 6.02).abs() < 0.05,
            "{}",
            rep.mean_diff_db
        );
        let w = &rep.bands[rep.worst.unwrap()];
        assert!(w.lo_hz < 1000.0 && w.hi_hz > 1000.0);
    }

    #[test]
    fn a_tone_moved_to_another_band_is_a_large_error_not_nan() {
        let r = sine(32_768, 48_000.0, 500.0, 0.5);
        let t = sine(32_768, 48_000.0, 4_000.0, 0.5);
        let rep = compare(&r, &t, 48_000, BandMode::Octave);
        assert!(rep.worst_abs_db() > 60.0);
        assert!(rep.bands.iter().all(|b| b.diff_db.is_finite()));
    }

    #[test]
    fn silence_and_short_signals_are_handled() {
        let z = vec![0.0; 100];
        let rep = compare(&z, &z, 48_000, BandMode::Octave);
        assert!(rep.bands.is_empty());
        assert_eq!(
            (rep.mean_diff_db, rep.worst, rep.worst_abs_db()),
            (0.0, None, 0.0)
        );
        let short = sine(1_000, 48_000.0, 1_000.0, 0.5);
        let gap = compare(&short, &z, 48_000, BandMode::Octave);
        assert!(gap.worst_abs_db() > 30.0 && gap.worst_abs_db().is_finite());
        assert_eq!(compare(&[], &[], 48_000, BandMode::Third).bands.len(), 0);
        assert_eq!(EMPTY_DB, DB_FLOOR);
    }
}
