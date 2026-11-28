//! Level difference and null depth of two aligned, equally long signals.

use super::signal::{amp_db, peak, rms, DB_CEIL, DB_FLOOR, SILENCE_AMP};

/// Level metrics of one aligned pair (`reference` vs `test`).
#[derive(Debug, Clone, PartialEq)]
pub struct LevelStats {
    /// Reference RMS in dB (floored at `DB_FLOOR`).
    pub rms_ref_db: f64,
    /// Test RMS in dB.
    pub rms_test_db: f64,
    /// `rms_test_db - rms_ref_db`.
    pub rms_diff_db: f64,
    /// Reference peak in dB.
    pub peak_ref_db: f64,
    /// Test peak in dB.
    pub peak_test_db: f64,
    /// `peak_test_db - peak_ref_db`.
    pub peak_diff_db: f64,
    /// Least-squares gain applied to the test, in dB of its magnitude.
    pub best_gain_db: f64,
    /// True when the least-squares gain is negative (inverted polarity).
    pub inverted: bool,
    /// Null depth: residual RMS over reference RMS after the best gain, in dB (more negative is
    /// better, `DB_FLOOR` for a perfect null, `DB_CEIL` when the reference is silent and the test
    /// is not).
    pub null_db: f64,
}

impl LevelStats {
    /// Stats of an empty range: every level at the floor, a perfect null.
    pub fn empty() -> Self {
        compare(&[], &[])
    }
}

/// Level metrics of `reference` against `test` (the slices are compared over the shorter length).
pub fn compare(reference: &[f64], test: &[f64]) -> LevelStats {
    let n = reference.len().min(test.len());
    let (r, t) = (&reference[..n], &test[..n]);
    let (rms_r, rms_t) = (rms(r), rms(t));
    let (pk_r, pk_t) = (amp_db(peak(r)), amp_db(peak(t)));
    let tt: f64 = t.iter().map(|v| v * v).sum();
    let rt: f64 = r.iter().zip(t).map(|(a, b)| a * b).sum();
    let gain = if tt > 0.0 { rt / tt } else { 0.0 };
    let res: f64 = r
        .iter()
        .zip(t)
        .map(|(a, b)| (a - gain * b).powi(2))
        .sum::<f64>();
    let rms_res = if n == 0 { 0.0 } else { (res / n as f64).sqrt() };
    let null_db = if rms_r <= SILENCE_AMP {
        // A silent reference leaves nothing to null: the best gain is 0, so the verdict hangs on
        // whether the test sounds (a gap) rather than on the residual.
        if rms_t <= SILENCE_AMP {
            DB_FLOOR
        } else {
            DB_CEIL
        }
    } else {
        amp_db(rms_res / rms_r)
    };
    let (db_r, db_t) = (amp_db(rms_r), amp_db(rms_t));
    LevelStats {
        rms_ref_db: db_r,
        rms_test_db: db_t,
        rms_diff_db: db_t - db_r,
        peak_ref_db: pk_r,
        peak_test_db: pk_t,
        peak_diff_db: pk_t - pk_r,
        best_gain_db: amp_db(gain.abs()),
        inverted: gain < 0.0,
        null_db,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(n: usize, amp: f64) -> Vec<f64> {
        (0..n).map(|i| amp * (0.05 * i as f64).sin()).collect()
    }

    #[test]
    fn identical_signals_are_a_perfect_null() {
        let x = tone(4_000, 0.5);
        let s = compare(&x, &x);
        assert_eq!(s.rms_diff_db, 0.0);
        assert_eq!(s.peak_diff_db, 0.0);
        assert_eq!(s.null_db, DB_FLOOR);
        assert!(s.best_gain_db.abs() < 1e-9 && !s.inverted);
    }

    #[test]
    fn known_gain_gives_the_known_level_difference_and_a_deep_null() {
        let r = tone(4_000, 0.5);
        let t = tone(4_000, 0.25);
        let s = compare(&r, &t);
        assert!((s.rms_diff_db + 6.0206).abs() < 1e-3);
        assert!((s.peak_diff_db + 6.0206).abs() < 0.05);
        assert!((s.best_gain_db - 6.0206).abs() < 1e-3);
        assert!(s.null_db < -100.0);
    }

    #[test]
    fn added_noise_sets_the_null_depth() {
        let r = tone(20_000, 0.5);
        let noise = crate::band_response::noise(20_000, 7, 0.005);
        let t: Vec<f64> = r
            .iter()
            .zip(&noise)
            .map(|(a, n)| a + f64::from(*n))
            .collect();
        let s = compare(&r, &t);
        // Residual 0.005 RMS over 0.3536 RMS = -37.0 dB; best-gain removes a little of it.
        assert!((s.null_db + 37.0).abs() < 0.6, "{}", s.null_db);
    }

    #[test]
    fn polarity_inversion_is_flagged_and_still_nulls() {
        let r = tone(1_000, 0.5);
        let t: Vec<f64> = r.iter().map(|v| -v).collect();
        let s = compare(&r, &t);
        assert!(s.inverted);
        assert!(s.null_db < -100.0);
    }

    #[test]
    fn silence_never_gives_nan_or_inf() {
        let z = vec![0.0; 100];
        let x = tone(100, 0.5);
        let both = compare(&z, &z);
        assert_eq!((both.rms_diff_db, both.null_db), (0.0, DB_FLOOR));
        let ref_silent = compare(&z, &x);
        assert_eq!(ref_silent.null_db, DB_CEIL);
        assert!(ref_silent.rms_diff_db > 100.0);
        let test_silent = compare(&x, &z);
        assert!((test_silent.null_db).abs() < 1e-9);
        assert!(test_silent.rms_diff_db < -100.0);
        for s in [both, ref_silent, test_silent, LevelStats::empty()] {
            for v in [s.rms_diff_db, s.peak_diff_db, s.best_gain_db, s.null_db] {
                assert!(v.is_finite());
            }
        }
    }
}
