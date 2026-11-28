//! Sample-accurate alignment: bounded-lag cross-correlation and the common (trimmed) range.
//!
//! Polarity: the best same-polarity peak is used when it correlates at least [`MIN_SAME_POLARITY`];
//! otherwise the strongest inverted peak is taken (negative correlation, `inverted` in the level
//! stats).
//!
//! Convention: lag `k` means `test[i + k]` matches `reference[i]`, so a positive lag is a test
//! render that starts late. The correlation `c[k] = sum_i r[i] * t[i + k]` is evaluated for
//! `|k| <= search_lag` with one zero-padded FFT of power-of-two length, so the cost does not
//! depend on the window size of the search.

use crate::band_response::fft;

/// Amplitude at which a signal counts as started when the analysis window is placed.
/// ASSUMED: tool convention (-80 dBFS), well above the 16 bit dither floor.
pub const ONSET_AMP: f64 = 1e-4;

/// Smallest normalised same-polarity correlation accepted before an inverted match is considered.
/// ASSUMED: tool convention; two renders of one patch correlate above 0.9, unrelated ones below 0.1.
pub const MIN_SAME_POLARITY: f64 = 0.3;

/// Result of the lag search.
#[derive(Debug, Clone, PartialEq)]
pub struct Alignment {
    /// Lag in frames (`test[i + lag]` matches `reference[i]`).
    pub lag: i64,
    /// Correlation at the lag, normalised by the window energies (`-1..=1`, 0 if undefined).
    pub correlation: f64,
    /// True when the best lag sits on the edge of the search window (the true lag may be outside).
    pub at_search_edge: bool,
    /// Height of the strongest other correlation peak over the chosen one (`0..=1`). Near 1 means
    /// a second lag fits almost as well (a stationary tone repeats every period); information only.
    pub ambiguity: f64,
}

/// First index where `|x|` reaches [`ONSET_AMP`].
pub fn onset(x: &[f64]) -> Option<usize> {
    x.iter().position(|v| v.abs() >= ONSET_AMP)
}

/// Finds the lag in `[-search_lag, search_lag]` that maximises `|c[k]|`.
///
/// The analysis window starts at the earlier of the two onsets and spans `window` frames in each
/// signal. Ties go to the smallest `|k|`, then the negative lag. A signal without an onset gives
/// lag 0 and correlation 0.
pub fn find_lag(reference: &[f64], test: &[f64], search_lag: usize, window: usize) -> Alignment {
    let none = Alignment {
        lag: 0,
        correlation: 0.0,
        at_search_edge: false,
        ambiguity: 0.0,
    };
    let (Some(or), Some(ot)) = (onset(reference), onset(test)) else {
        return none;
    };
    let start = or.min(ot);
    let r = &reference[start..reference.len().min(start + window)];
    let t = &test[start..test.len().min(start + window)];
    // Correlation is zero beyond the longer window, so a larger search costs memory for nothing.
    let search_lag = search_lag.min(r.len().max(t.len()));
    let m = (r.len().max(t.len()) + search_lag)
        .next_power_of_two()
        .max(2);
    let load = |x: &[f64]| {
        let mut v = vec![(0.0, 0.0); m];
        for (d, s) in v.iter_mut().zip(x) {
            d.0 = *s;
        }
        fft(&mut v);
        v
    };
    let (a, b) = (load(r), load(t));
    // conj(A) * B, then an inverse FFT through the conjugation identity.
    let mut c: Vec<(f64, f64)> = a
        .iter()
        .zip(&b)
        .map(|(x, y)| (x.0 * y.0 + x.1 * y.1, -(x.0 * y.1 - x.1 * y.0)))
        .collect();
    fft(&mut c);
    let at = |k: i64| {
        c[if k >= 0 {
            k as usize
        } else {
            m - (-k) as usize
        }]
        .0 / m as f64
    };
    let l = search_lag.min(m / 2 - 1) as i64;
    let norm = (r.iter().map(|v| v * v).sum::<f64>() * t.iter().map(|v| v * v).sum::<f64>()).sqrt();
    if norm <= 0.0 {
        return none;
    }
    // Best positive and best negative peak, scanning by increasing |k| so ties keep the smallest lag.
    let (mut pos, mut neg) = ((0i64, at(0)), (0i64, at(0)));
    for step in 1..=l {
        for k in [-step, step] {
            let v = at(k);
            if v > pos.1 {
                pos = (k, v);
            }
            if v < neg.1 {
                neg = (k, v);
            }
        }
    }
    // Same polarity wins unless it correlates poorly: |c| alone cannot tell a half-period shift of
    // an odd-symmetric tone from a polarity inversion.
    let (best, best_v) = if pos.1 / norm >= MIN_SAME_POLARITY || -neg.1 <= pos.1 {
        pos
    } else {
        neg
    };
    // Strongest other local maximum of |c| (the periodic-ambiguity measure).
    let mut other = 0.0f64;
    for k in -l + 1..l {
        let (a, b, d) = (at(k - 1).abs(), at(k).abs(), at(k + 1).abs());
        if b >= a && b >= d && k != best && b > other {
            other = b;
        }
    }
    Alignment {
        lag: best,
        correlation: (best_v / norm).clamp(-1.0, 1.0),
        at_search_edge: l > 0 && best.abs() == l,
        ambiguity: (other / best_v.abs()).clamp(0.0, 1.0),
    }
}

/// Common range for a lag: `(start_in_reference, frames)`; the test starts at `start + lag`.
pub fn overlap(ref_frames: usize, test_frames: usize, lag: i64) -> (usize, usize) {
    let start = (-lag).max(0);
    let end = (ref_frames as i64).min(test_frames as i64 - lag);
    (start as usize, (end - start).max(0) as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decaying two-tone burst with a click: aperiodic, so the lag is unambiguous.
    pub(crate) fn burst(n: usize, delay: usize) -> Vec<f64> {
        (0..n)
            .map(|i| {
                if i < delay {
                    return 0.0;
                }
                let t = (i - delay) as f64;
                (-t / 6_000.0).exp()
                    * (0.6 * (0.057 * t).sin()
                        + 0.3 * (0.1313 * t).sin()
                        + 0.2 * (t == 0.0) as u8 as f64)
            })
            .collect()
    }

    #[test]
    fn known_delay_is_recovered_in_both_directions() {
        let r = burst(20_000, 100);
        for d in [0usize, 1, 7, 333] {
            let t = burst(20_000, 100 + d);
            let a = find_lag(&r, &t, 500, 1 << 15);
            assert_eq!(a.lag, d as i64, "delay {d}");
            assert!(a.correlation > 0.99);
            let b = find_lag(&t, &r, 500, 1 << 15);
            assert_eq!(b.lag, -(d as i64));
        }
    }

    #[test]
    fn lag_outside_the_search_window_is_flagged_at_the_edge() {
        // Smooth bumps: the correlation rises monotonically towards the true lag of 500.
        let bump = |c: f64| -> Vec<f64> {
            (0..4_000)
                .map(|i| (-((i as f64 - c) / 300.0).powi(2)).exp())
                .collect()
        };
        let a = find_lag(&bump(1_000.0), &bump(1_500.0), 200, 1 << 13);
        assert!(a.at_search_edge);
        assert_eq!(a.lag, 200);
        let b = find_lag(&bump(1_000.0), &bump(1_500.0), 800, 1 << 13);
        assert_eq!((b.lag, b.at_search_edge), (500, false));
    }

    /// Decaying noise burst (no periodicity at all), `delay` frames late.
    fn noise_burst(n: usize, delay: usize) -> Vec<f64> {
        let noise = crate::band_response::noise(n, 9, 0.3);
        (0..n)
            .map(|i| {
                if i < delay {
                    0.0
                } else {
                    f64::from(noise[i - delay]) * (-((i - delay) as f64) / 3_000.0).exp()
                }
            })
            .collect()
    }

    #[test]
    fn inverted_polarity_is_found_when_nothing_correlates_positively() {
        let r = noise_burst(10_000, 50);
        let t: Vec<f64> = noise_burst(10_000, 53).iter().map(|v| -v).collect();
        let a = find_lag(&r, &t, 100, 1 << 14);
        assert_eq!(a.lag, 3);
        assert!(a.correlation < -0.99);
        // The same pair with its polarity kept is the plain positive match.
        let p = find_lag(&r, &noise_burst(10_000, 53), 100, 1 << 14);
        assert_eq!((p.lag, p.correlation > 0.99), (3, true));
    }

    #[test]
    fn a_half_period_shift_is_not_mistaken_for_polarity_inversion() {
        // Odd-symmetric tone (fundamental plus third harmonic) with different decay times: the
        // half-period lag correlates almost as strongly (negatively) as lag 0.
        let tone = |t60: f64| -> Vec<f64> {
            (0..20_000)
                .map(|i| {
                    let t = i as f64 / 48_000.0;
                    let env = (t / 0.005).min(1.0) * 10f64.powf(-3.0 * t / t60);
                    env * (0.6 * (std::f64::consts::TAU * 261.6 * t).sin()
                        + 0.3 * (std::f64::consts::TAU * 784.8 * t).sin())
                })
                .collect()
        };
        let a = find_lag(&tone(1.2), &tone(2.5), 2_400, 1 << 15);
        assert_eq!(a.lag, 0);
        assert!(a.correlation > 0.9);
    }

    #[test]
    fn ambiguity_is_high_for_a_stationary_tone_and_low_for_noise() {
        let tone: Vec<f64> = (0..8_000).map(|i| (0.05 * i as f64).sin()).collect();
        assert!(find_lag(&tone, &tone, 500, 1 << 13).ambiguity > 0.9);
        let b = noise_burst(8_000, 0);
        assert!(find_lag(&b, &b, 500, 1 << 13).ambiguity < 0.5);
    }

    #[test]
    fn a_huge_search_lag_is_clamped_instead_of_exhausting_memory() {
        let r = burst(4_000, 10);
        let t = burst(4_000, 25);
        let a = find_lag(&r, &t, usize::MAX, 1 << 13);
        assert_eq!(a.lag, 15);
        assert_eq!(find_lag(&r, &t, 100_000_000_000, 1 << 13).lag, 15);
    }

    #[test]
    fn silent_input_gives_lag_zero() {
        let r = burst(1_000, 10);
        let z = vec![0.0; 1_000];
        assert_eq!(find_lag(&r, &z, 50, 1 << 12).lag, 0);
        assert_eq!(find_lag(&z, &z, 50, 1 << 12).correlation, 0.0);
        assert_eq!(onset(&z), None);
        assert_eq!(onset(&r), Some(10));
    }

    #[test]
    fn overlap_trims_head_and_tail() {
        assert_eq!(overlap(100, 100, 0), (0, 100));
        assert_eq!(overlap(100, 100, 10), (0, 90));
        assert_eq!(overlap(100, 100, -10), (10, 90));
        assert_eq!(overlap(100, 50, 10), (0, 40));
        assert_eq!(overlap(10, 10, 50), (0, 0));
        assert_eq!(overlap(0, 10, 0), (0, 0));
    }
}
