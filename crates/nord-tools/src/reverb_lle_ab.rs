//! The program reverb of the LLE against the port `FwReverbMulti` on the same dry signal.
//!
//! The LLE runs one program twice, with `kRvbAmt` 0 (the reverb passes its input through) and with
//! the amount under test. The port is fed the amount 0 render. Both wet parts are what is left
//! after `reverb_dry(amount) * dry` is taken out, so dry path differences cancel
//! (`docs/research/reverb-lle-vs-port.md`). Levels and decay only: nothing here reads firmware
//! bytes, the WAVs are local files.

use nord_core::fx::fw_map::{reverb_dry, reverb_send};
use nord_core::fx::FwReverbMulti;

/// Planar stereo signal.
pub type Stereo = [Vec<f32>; 2];

/// The port's output for `dry` at `kRvbType` `rvb_type` and UI amount `ui` (0..=127), one call
/// per frame at the rate of `dry` (no rate conversion: the LLE renders at the DSP frame rate).
pub fn port_render(dry: &Stereo, rvb_type: usize, ui: f32) -> Option<Stereo> {
    let mut rv = FwReverbMulti::new(rvb_type)?;
    rv.set_amount(ui, true);
    let n = dry[0].len().min(dry[1].len());
    let mut out: Stereo = [Vec::with_capacity(n), Vec::with_capacity(n)];
    for (&l, &r) in dry[0].iter().zip(&dry[1]) {
        let y = rv.process_frame([l, r]);
        out[0].push(y[0]);
        out[1].push(y[1]);
    }
    Some(out)
}

/// Frames by which the port's output lags its input (`port_render`, both dry and wet).
pub const PORT_LATENCY: usize = 4;

/// `full` without its dry part: `full - reverb_dry(ui) * dry`, `dry` delayed by `lag` frames
/// ([`PORT_LATENCY`] for the port, 0 for two renders of the same chain).
pub fn wet_part(full: &Stereo, dry: &Stereo, ui: f32, lag: usize) -> Stereo {
    let g = reverb_dry(ui);
    let ch = |c: usize| {
        full[c]
            .iter()
            .enumerate()
            .take(dry[c].len())
            .map(|(n, f)| f - n.checked_sub(lag).map_or(0.0, |k| g * dry[c][k]))
            .collect()
    };
    [ch(0), ch(1)]
}

/// RMS of both channels over `from_s..to_s`, in dB re full scale; `None` for an empty or silent
/// window.
pub fn level_db(x: &Stereo, rate: f64, from_s: f64, to_s: f64) -> Option<f64> {
    let n = x[0].len().min(x[1].len());
    let a = ((from_s * rate) as usize).min(n);
    let b = ((to_s * rate) as usize).min(n);
    let sum: f64 = x
        .iter()
        .flat_map(|c| &c[a..b.max(a)])
        .map(|&v| f64::from(v) * f64::from(v))
        .sum();
    (b > a && sum > 0.0).then(|| 10.0 * (sum / (2.0 * (b - a) as f64)).log10())
}

/// Decay time for 60 dB from a least squares line through the window levels of `from_s..to_s`
/// (windows of `win_s`). `None` with under three windows or a level that does not fall.
pub fn decay_t60(x: &Stereo, rate: f64, from_s: f64, to_s: f64, win_s: f64) -> Option<f64> {
    let count = ((to_s - from_s) / win_s).floor() as usize;
    let points: Vec<(f64, f64)> = (0..count)
        .filter_map(|i| {
            let t = from_s + i as f64 * win_s;
            level_db(x, rate, t, t + win_s).map(|db| (t, db))
        })
        .collect();
    if points.len() < 3 {
        return None;
    }
    let n = points.len() as f64;
    let (mt, md) = points
        .iter()
        .fold((0.0, 0.0), |(a, b), &(t, d)| (a + t / n, b + d / n));
    let num: f64 = points.iter().map(|&(t, d)| (t - mt) * (d - md)).sum();
    let den: f64 = points.iter().map(|&(t, _)| (t - mt) * (t - mt)).sum();
    let slope = num / den;
    (slope < 0.0).then(|| -60.0 / slope)
}

/// The send word of `ui`, for the report.
pub fn send_word(ui: f32) -> f32 {
    reverb_send(ui)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn burst(n: usize) -> Stereo {
        let mono: Vec<f32> = (0..n)
            .map(|i| {
                if i < 2000 {
                    ((i % 97) as f32 / 97.0 - 0.5) * 0.2
                } else {
                    0.0
                }
            })
            .collect();
        [mono.clone(), mono]
    }

    /// Frames of silence in front of a burst: the port's dry gain glides from 0 (pole 0.9913 per
    /// call of 4 frames), so it needs this long to reach its word.
    const LEAD: usize = 40_000;

    fn late_burst(n: usize) -> Stereo {
        burst(n).map(|c| [vec![0.0; LEAD], c].concat())
    }

    /// Largest difference between the port's output and `gain` times `dry`, latency taken out.
    fn dry_error(out: &Stereo, dry: &Stereo, gain: f32) -> f32 {
        (LEAD..dry[0].len() - PORT_LATENCY)
            .map(|n| (out[0][n + PORT_LATENCY] - gain * dry[0][n]).abs())
            .fold(0.0, f32::max)
    }

    #[test]
    fn amount_zero_returns_the_dry_signal_late_by_the_block() {
        let dry = late_burst(2048);
        let out = port_render(&dry, 8, 0.0).unwrap();
        assert!(dry_error(&out, &dry, 1.0) < 1e-4);
        assert!(port_render(&dry, 1, 0.0).is_none());
    }

    #[test]
    fn wet_part_takes_out_the_dry_word_at_the_given_lag() {
        let dry = late_burst(2048);
        let g = reverb_dry(38.0);
        let full = [
            dry[0].iter().map(|v| g * v).collect(),
            dry[1].iter().map(|v| g * v).collect(),
        ];
        let wet = wet_part(&full, &dry, 38.0, 0);
        assert_eq!(level_db(&wet, 48_000.0, 0.0, 1.0), None);
        // The port returns the dry word `PORT_LATENCY` frames late; the reverb itself is still
        // silent this soon after the onset.
        let out = port_render(&dry, 8, 38.0).unwrap();
        let onset = |w: &Stereo| {
            let from = LEAD as f64 / 48_000.0;
            level_db(w, 48_000.0, from, from + 100.0 / 48_000.0)
        };
        let aligned = onset(&wet_part(&out, &dry, 38.0, PORT_LATENCY));
        let unaligned = onset(&wet_part(&out, &dry, 38.0, 0));
        assert!(aligned.unwrap_or(-200.0) < -90.0, "{aligned:?}");
        assert!(unaligned.unwrap() > -60.0, "{unaligned:?}");
        assert!(send_word(38.0) > 0.0 && send_word(0.0) == 0.0);
    }

    #[test]
    fn decay_of_a_known_exponential_is_recovered() {
        let rate = 8_000.0;
        // 60 dB in 2 s
        let x: Vec<f32> = (0..16_000)
            .map(|i| 10f64.powf(-3.0 * (i as f64 / rate) / 2.0) as f32)
            .collect();
        let s = [x.clone(), x];
        let t60 = decay_t60(&s, rate, 0.0, 2.0, 0.1).unwrap();
        assert!((t60 - 2.0).abs() < 0.01, "{t60}");
        assert_eq!(decay_t60(&s, rate, 0.0, 0.2, 0.1), None);
    }
}
