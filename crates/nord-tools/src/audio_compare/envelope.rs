//! Time-domain envelope metrics of one segment: attack time and decay slope / T60.
//!
//! - Attack: the signal is rectified and smoothed with a centred moving average of
//!   [`ENV_SMOOTH_S`]; attack time is the time between the first frames at 10 % and 90 % of the
//!   envelope peak (the rise time). Segments whose peak is below [`ATTACK_MIN_PEAK`] have none.
//! - Decay: mean-square level in dB over non-overlapping hops of [`HOP_S`]. A least-squares line
//!   is fitted from the loudest hop to the last hop above [`DECAY_FLOOR_DB`] (stopping at the
//!   first hop below it); `T60 = -60 / slope` when the slope is steeper than [`MIN_SLOPE_DB_S`].
//!
//! Unlike `tools/emu_vs_hw.py` (tail after a note release) the decay is measured from the peak to
//! the end of the segment, so the caller chooses what is measured by choosing the segment.

use super::signal::DB_FLOOR;

/// Moving-average length of the attack envelope in seconds.
/// ASSUMED: inherited from `tools/emu_vs_hw.py` (`ENV_SMOOTH_S`), no new evidence.
pub const ENV_SMOOTH_S: f64 = 0.002;

/// Segments whose envelope peak is below this have no attack time (linear, about -60 dBFS).
/// ASSUMED: inherited from `tools/emu_vs_hw.py` (`ATTACK_MIN_PEAK`), no new evidence.
pub const ATTACK_MIN_PEAK: f64 = 1e-3;

/// Hop of the decay level track in seconds.
/// ASSUMED: inherited from `tools/emu_vs_hw.py` (`T60_HOP_S`), no new evidence.
pub const HOP_S: f64 = 0.01;

/// Hops below this level (dB mean square) end the decay fit.
/// ASSUMED: tool convention (-80 dBFS), above the 16 bit quantisation noise of a normal render.
pub const DECAY_FLOOR_DB: f64 = -80.0;

/// Fewest hops a decay fit needs (80 ms with the default hop).
/// ASSUMED: tool convention; fewer points make the slope noise-dominated.
pub const MIN_HOPS: usize = 8;

/// A decay slower than this (dB/s, negative) has no T60 (it would exceed 120 s).
/// ASSUMED: tool convention.
pub const MIN_SLOPE_DB_S: f64 = -0.5;

/// Envelope metrics of one segment.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Envelope {
    /// 10 % to 90 % rise time in ms.
    pub attack_ms: Option<f64>,
    /// Decay slope in dB/s (negative when decaying).
    pub slope_db_s: Option<f64>,
    /// `-60 / slope_db_s` in seconds when the slope is steeper than [`MIN_SLOPE_DB_S`].
    pub t60_s: Option<f64>,
}

/// Rectified moving average (`n` taps, centred, zero padded, divided by `n` at the edges too).
fn smoothed_abs(x: &[f64], n: usize) -> Vec<f64> {
    let mut prefix = Vec::with_capacity(x.len() + 1);
    prefix.push(0.0);
    for v in x {
        prefix.push(prefix[prefix.len() - 1] + v.abs());
    }
    (0..x.len())
        .map(|i| {
            let lo = (i + n / 2).saturating_sub(n - 1).min(x.len());
            let hi = (i + n / 2 + 1).min(x.len());
            (prefix[hi] - prefix[lo]) / n as f64
        })
        .collect()
}

fn attack_ms(x: &[f64], rate: u32) -> Option<f64> {
    let n = ((ENV_SMOOTH_S * f64::from(rate)).round() as usize).max(1);
    let env = smoothed_abs(x, n);
    let peak = env.iter().fold(0.0f64, |m, v| m.max(*v));
    if peak < ATTACK_MIN_PEAK {
        return None;
    }
    let first = |frac: f64| env.iter().position(|v| *v >= frac * peak);
    Some((first(0.9)? - first(0.1)?) as f64 * 1000.0 / f64::from(rate))
}

fn decay(x: &[f64], rate: u32) -> (Option<f64>, Option<f64>) {
    let hop = ((HOP_S * f64::from(rate)).round() as usize).max(1);
    let db: Vec<f64> = x
        .chunks_exact(hop)
        .map(|c| {
            10.0 * (c.iter().map(|v| v * v).sum::<f64>() / hop as f64)
                .max(1e-12)
                .log10()
        })
        .collect();
    let Some(peak) = db
        .iter()
        .enumerate()
        .fold(None, |b: Option<usize>, (i, v)| match b {
            Some(j) if db[j] >= *v => Some(j),
            _ => Some(i),
        })
    else {
        return (None, None);
    };
    let len = db[peak..]
        .iter()
        .take_while(|v| **v > DECAY_FLOOR_DB.max(DB_FLOOR))
        .count();
    if len < MIN_HOPS {
        return (None, None);
    }
    let pts = &db[peak..peak + len];
    let n = len as f64;
    let (sx, sy) = (n * (n - 1.0) / 2.0, pts.iter().sum::<f64>());
    let sxx = (n - 1.0) * n * (2.0 * n - 1.0) / 6.0;
    let sxy: f64 = pts.iter().enumerate().map(|(i, v)| i as f64 * v).sum();
    let per_hop = (n * sxy - sx * sy) / (n * sxx - sx * sx);
    let slope = per_hop / (hop as f64 / f64::from(rate));
    let t60 = (slope < MIN_SLOPE_DB_S).then(|| -60.0 / slope);
    (Some(slope), t60)
}

/// Attack time, decay slope and T60 of `x` at `rate` Hz.
pub fn analyse(x: &[f64], rate: u32) -> Envelope {
    let (slope_db_s, t60_s) = decay(x, rate);
    Envelope {
        attack_ms: attack_ms(x, rate),
        slope_db_s,
        t60_s,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 8_000;

    /// 440 Hz sine with a linear attack of `attack_s` and an exponential decay of `t60` s.
    fn note(secs: f64, attack_s: f64, t60: f64) -> Vec<f64> {
        (0..(secs * f64::from(RATE)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                let up = (t / attack_s).min(1.0);
                let down = 10f64.powf(-3.0 * t / t60); // -60 dB (amplitude 1e-3) after t60
                0.8 * up * down * (std::f64::consts::TAU * 440.0 * t).sin()
            })
            .collect()
    }

    #[test]
    fn decay_slope_and_t60_match_the_constructed_values() {
        let e = analyse(&note(1.5, 0.001, 1.0), RATE);
        let slope = e.slope_db_s.unwrap();
        assert!((slope + 60.0).abs() < 1.5, "slope {slope}");
        assert!((e.t60_s.unwrap() - 1.0).abs() < 0.05, "t60 {:?}", e.t60_s);
        let slow = analyse(&note(1.5, 0.001, 3.0), RATE);
        assert!((slow.t60_s.unwrap() - 3.0).abs() < 0.15);
    }

    #[test]
    fn attack_time_follows_the_construction() {
        let fast = analyse(&note(1.0, 0.005, 5.0), RATE).attack_ms.unwrap();
        let slow = analyse(&note(1.0, 0.050, 5.0), RATE).attack_ms.unwrap();
        // Linear ramp: 10 % to 90 % takes 80 % of the ramp (the envelope is the rectified mean).
        assert!((slow - 40.0).abs() < 6.0, "slow {slow}");
        assert!(fast < slow && (fast - 4.0).abs() < 2.5, "fast {fast}");
    }

    #[test]
    fn steady_tones_have_no_t60_and_quiet_segments_no_attack() {
        let steady: Vec<f64> = note(1.0, 0.001, 1e9);
        let e = analyse(&steady, RATE);
        assert!(e.t60_s.is_none());
        assert!(e.slope_db_s.is_some_and(|s| s.abs() < 0.5));
        let quiet: Vec<f64> = steady.iter().map(|v| v * 1e-4).collect();
        assert!(analyse(&quiet, RATE).attack_ms.is_none());
    }

    #[test]
    fn silent_short_and_empty_segments_are_handled() {
        assert_eq!(analyse(&[], RATE), Envelope::default());
        assert_eq!(analyse(&vec![0.0; 4_000], RATE), Envelope::default());
        assert_eq!(analyse(&note(0.05, 0.001, 1.0), RATE).slope_db_s, None);
    }

    #[test]
    fn smoothing_is_a_centred_average_with_zero_padding() {
        let s = smoothed_abs(&[0.0, 0.0, 4.0, 0.0, 0.0], 3);
        assert_eq!(s, vec![0.0, 4.0 / 3.0, 4.0 / 3.0, 4.0 / 3.0, 0.0]);
        assert_eq!(smoothed_abs(&[2.0, -2.0], 1), vec![2.0, 2.0]);
    }
}
