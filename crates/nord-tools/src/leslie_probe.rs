//! Measurement helpers of the `leslie_probe` binary: amplitude and frequency modulation (Doppler)
//! depth and rate of a stereo output lane, and the ARM rotor speed words.
//!
//! The firmware Leslie (`0x1256AD`) is driven directly with test signals; nothing here reads
//! firmware, samples or audio. Findings: `docs/research/leslie-gate.md`.

use std::f64::consts::PI;

/// DSP frame rate of the firmware, 44,444,000 / 1024 Hz (`docs/research/dsp-frame-rate.md`).
pub const FS_DSP: f64 = nord_sharc::audio_clock::FRAME_RATE_HZ;
/// Frames per envelope block (about 2.95 ms at [`FS_DSP`]).
pub const BLOCK: usize = 128;

/// ARM speed word of a nominal rotor rate: `int(hz * 8388607 / 11025) << 8`
/// (VERIFIED, `docs/research/arm-part-activation.md`; slow 0.80 Hz gives `0x26000`).
pub fn speed_word(nominal_hz: f64) -> u32 {
    ((nominal_hz * 8_388_607.0 / 11_025.0).trunc().max(0.0) as u32) << 8
}

/// The three words `[0xB2F25 rotor, 0xB2F26 horn, 0xB2FA1 horn follower]` for nominal rates;
/// the follower is `0.5748 x` the horn (EMPIRICAL, `organ/rotary.rs`).
pub fn speed_words(rotor_hz: f64, horn_hz: f64) -> [u32; 3] {
    [
        speed_word(rotor_hz),
        speed_word(horn_hz),
        speed_word(horn_hz * 0.5748),
    ]
}

/// RMS of consecutive blocks of [`BLOCK`] samples.
pub fn block_rms(x: &[f32]) -> Vec<f64> {
    x.as_chunks::<BLOCK>()
        .0
        .iter()
        .map(|c| (c.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / BLOCK as f64).sqrt())
        .collect()
}

/// Peak-to-peak depth `(p95 - p5) / (p95 + p5)` of an envelope (0 = steady, 1 = full).
pub fn am_depth(env: &[f64]) -> f64 {
    if env.is_empty() {
        return 0.0;
    }
    let mut s = env.to_vec();
    s.sort_by(f64::total_cmp);
    let at = |q: f64| s[((s.len() - 1) as f64 * q).round() as usize];
    let (hi, lo) = (at(0.95), at(0.05));
    if hi + lo <= 0.0 {
        0.0
    } else {
        (hi - lo) / (hi + lo)
    }
}

/// Strongest component of `x` (sampled at `rate`, mean removed, Hann window) in `lo..hi` Hz:
/// `(Hz, peak amplitude)`. Direct DFT, 0.05 Hz grid.
pub fn spectral_peak(x: &[f64], rate: f64, lo: f64, hi: f64) -> (f64, f64) {
    let n = x.len() as f64;
    let mean = x.iter().sum::<f64>() / n.max(1.0);
    let mut best = (0.0, 0.0);
    let mut f = lo;
    while f <= hi {
        let (mut re, mut im) = (0.0, 0.0);
        for (k, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (2.0 * PI * k as f64 / n).cos();
            let a = 2.0 * PI * f * k as f64 / rate;
            re += (v - mean) * w * a.cos();
            im += (v - mean) * w * a.sin();
        }
        let amplitude = 2.0 * (re * re + im * im).sqrt() / (n * 0.5);
        if amplitude > best.1 {
            best = (f, amplitude);
        }
        f += 0.05;
    }
    best
}

/// Strongest envelope component in `lo..hi` Hz: `(rate Hz, depth)`, the peak amplitude over the
/// mean. `block_rate` is the envelope sample rate (`FS_DSP / BLOCK`).
pub fn envelope_peak(env: &[f64], block_rate: f64, lo: f64, hi: f64) -> (f64, f64) {
    let mean = env.iter().sum::<f64>() / (env.len() as f64).max(1.0);
    if mean <= 0.0 {
        return (0.0, 0.0);
    }
    let (hz, amplitude) = spectral_peak(env, block_rate, lo, hi);
    (hz, amplitude / mean)
}

/// Window of the frequency demodulator, frames (about 24 ms: passes modulation up to some 10 Hz,
/// rejects the image at twice a carrier of 100 Hz and up).
pub const FM_WINDOW: usize = 8 * BLOCK;

/// Frequency of `y` minus `carrier` (Hz), one value per [`BLOCK`] frames: quadrature
/// demodulation under a Hann window of [`FM_WINDOW`] frames, then the phase step between hops.
/// Recovers a 6.9 Hz delay swing within 2 % up to a 4.4 kHz carrier. A deviation above about
/// 65 Hz is attenuated (8 kHz with a 0.3 ms swing reads 22 % low).
pub fn frequency_deviation(y: &[f32], carrier: f64, fs: f64) -> Vec<f64> {
    let window: Vec<f64> = (0..FM_WINDOW)
        .map(|k| 0.5 - 0.5 * (2.0 * PI * k as f64 / FM_WINDOW as f64).cos())
        .collect();
    let phase = (0..y.len().saturating_sub(FM_WINDOW))
        .step_by(BLOCK)
        .map(|start| {
            let (mut i, mut q) = (0.0, 0.0);
            for (k, w) in window.iter().enumerate() {
                let n = start + k;
                let a = 2.0 * PI * carrier * n as f64 / fs;
                i += w * f64::from(y[n]) * a.cos();
                q -= w * f64::from(y[n]) * a.sin();
            }
            q.atan2(i)
        });
    let mut out = Vec::new();
    let mut last: Option<f64> = None;
    for p in phase {
        if let Some(l) = last {
            let step = (p - l + PI).rem_euclid(2.0 * PI) - PI;
            out.push(step / (2.0 * PI) * fs / BLOCK as f64);
        }
        last = Some(p);
    }
    out
}

/// Delay excursion (ms, peak) that gives a frequency deviation of `deviation_hz` on a carrier of
/// `carrier` Hz when the delay swings at `rate` Hz.
pub fn delay_swing_ms(deviation_hz: f64, rate: f64, carrier: f64) -> f64 {
    if rate <= 0.0 || carrier <= 0.0 {
        return 0.0;
    }
    deviation_hz / (2.0 * PI * rate * carrier) * 1_000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dsp_frame_rate_is_one_number_across_crates() {
        // `nord-sharc` derives it (`audio_clock`), `nord-core` runs the engines at it
        assert_eq!(FS_DSP, nord_core::organ::FIRMWARE_FRAME_RATE_HZ);
        assert_eq!(FS_DSP, 44_444_000.0 / 1024.0);
    }

    #[test]
    fn slow_horn_word_is_the_arm_word() {
        assert_eq!(speed_word(0.80), 0x26000);
        assert_eq!(speed_word(0.73), 0x22b00);
        assert_eq!(speed_words(0.73, 0.80), [0x22b00, 0x26000, 0x15d00]);
    }

    #[test]
    fn envelope_peak_finds_a_known_modulation() {
        let br = FS_DSP / BLOCK as f64;
        let env: Vec<f64> = (0..(br * 4.0) as usize)
            .map(|k| 1.0 + 0.3 * (2.0 * PI * 6.0 * k as f64 / br).sin())
            .collect();
        let (hz, depth) = envelope_peak(&env, br, 0.3, 20.0);
        assert!((hz - 6.0).abs() < 0.15, "rate {hz}");
        assert!((depth - 0.3).abs() < 0.03, "depth {depth}");
        assert!(am_depth(&env) > 0.25 && am_depth(&[1.0; 50]) < 1e-9);
    }

    #[test]
    fn block_rms_of_a_constant_is_the_constant() {
        let r = block_rms(&[0.5f32; 3 * BLOCK]);
        assert_eq!(r.len(), 3);
        assert!(r.iter().all(|v| (v - 0.5).abs() < 1e-9));
    }

    /// A carrier behind a delay swinging `0.3 ms` at 6 Hz: rate, deviation and swing come back.
    #[test]
    fn the_demodulator_recovers_a_known_delay_modulation() {
        let (carrier, rate, swing) = (330.0, 6.0, 0.3e-3);
        let y: Vec<f32> = (0..(FS_DSP * 4.0) as usize)
            .map(|k| {
                let t = k as f64 / FS_DSP;
                let d = swing * (2.0 * PI * rate * t).sin();
                (2.0 * PI * carrier * (t - d)).sin() as f32
            })
            .collect();
        let dev = frequency_deviation(&y, carrier, FS_DSP);
        let (hz, amplitude) = spectral_peak(&dev, FS_DSP / BLOCK as f64, 0.3, 20.0);
        assert!((hz - rate).abs() < 0.15, "rate {hz}");
        let want = 2.0 * PI * rate * swing * carrier;
        assert!((amplitude / want - 1.0).abs() < 0.1, "{amplitude} {want}");
        let ms = delay_swing_ms(amplitude, hz, carrier);
        assert!((ms / 0.3 - 1.0).abs() < 0.1, "{ms}");
    }

    #[test]
    fn a_steady_carrier_has_no_deviation() {
        let y: Vec<f32> = (0..20_000)
            .map(|k| (2.0 * PI * 440.0 * k as f64 / FS_DSP).sin() as f32)
            .collect();
        let dev = frequency_deviation(&y, 440.0, FS_DSP);
        assert!(!dev.is_empty() && dev.iter().all(|d| d.abs() < 0.01));
        assert!(frequency_deviation(&y[..100], 440.0, FS_DSP).is_empty());
        assert_eq!(delay_swing_ms(1.0, 0.0, 440.0), 0.0);
    }
}
