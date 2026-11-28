//! Synthetic fixtures shared by the `audio_compare` unit tests (deterministic, no files).

use super::signal::Signal;

/// Sample rate of every fixture.
pub const RATE: u32 = 8_000;

/// A plucked-note stand-in: two decaying partials after a short linear attack (aperiodic).
pub fn synth(n: usize, delay: usize, gain: f64) -> Vec<f32> {
    (0..n)
        .map(|i| {
            if i < delay {
                return 0.0;
            }
            let t = (i - delay) as f64 / f64::from(RATE);
            let env = (t / 0.004).min(1.0) * 10f64.powf(-3.0 * t / 1.5);
            (gain
                * env
                * (0.6 * (std::f64::consts::TAU * 440.0 * t).sin()
                    + 0.3 * (std::f64::consts::TAU * 1_330.0 * t).sin())) as f32
        })
        .collect()
}

pub fn sig(ch: &[Vec<f32>]) -> Signal {
    Signal::from_f32(ch, RATE)
}

/// Mono [`Signal`] of `x` at [`RATE`].
pub fn sig1(x: &[f32]) -> Signal {
    sig(std::slice::from_ref(&x.to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_fixture_is_deterministic_delayed_and_scaled() {
        let (a, b) = (synth(2_000, 0, 1.0), synth(2_000, 10, 0.5));
        assert_eq!(a, synth(2_000, 0, 1.0));
        assert!(b[..10].iter().all(|v| *v == 0.0));
        assert!((f64::from(b[500]) - 0.5 * f64::from(a[490])).abs() < 1e-6);
        assert_eq!(sig1(&a).rate, RATE);
        assert_eq!(sig1(&a), sig(&[a]));
    }
}
