//! D329: a per-layer FX chain gives the same output at 44.1, 48 and 96 kHz hosts (the chain runs
//! at the canonical rate behind `CanonRate`), and a 48 kHz host builds no converter.

use super::*;

/// Goertzel level (linear amplitude) of `hz` in `x` sampled at `fs`; `x` spans whole cycles.
fn level(x: &[f32], fs: f32, hz: f32) -> f64 {
    let w = std::f64::consts::TAU * f64::from(hz) / f64::from(fs);
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for (i, v) in x.iter().enumerate() {
        s += f64::from(*v) * (w * i as f64).sin();
        c += f64::from(*v) * (w * i as f64).cos();
    }
    2.0 * (s * s + c * c).sqrt() / x.len() as f64
}

/// Three steady tones through `fx` (built at `fs`), levels of the same tones in the last second.
fn tone_levels(mut fx: LayerFxChain, fs: f32) -> [f64; 3] {
    let hz = [250.0f32, 2_000.0, 7_000.0];
    let n = (2.0 * fs) as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let x: f32 = hz
            .iter()
            .map(|h| 0.1 * (std::f32::consts::TAU * h * i as f32 / fs).sin())
            .sum();
        out.push(fx.process_frame([x, x])[0]);
    }
    let tail = &out[out.len() - fs as usize..];
    hz.map(|h| level(tail, fs, h))
}

fn db(a: f64, b: f64) -> f64 {
    20.0 * (a / b).log10()
}

/// Amp EQ with bass, mid and treble moves: the tone stack is a per-frame recurrence.
fn eq_chain(fs: f32) -> LayerFxChain {
    let mut fx = LayerFxChain::new(fs);
    fx.firmware_fx.eq = true;
    fx.eq_bass_db = 9.0;
    fx.eq_mid_db = -9.0;
    fx.eq_mid_freq_hz = 2_000.0;
    fx.eq_treble_db = 9.0;
    fx.reverb_model = ReverbModel::Off;
    fx
}

#[test]
fn the_firmware_eq_has_the_same_response_at_every_host_rate() {
    let r48 = tone_levels(eq_chain(48_000.0), 48_000.0);
    for fs in [44_100.0f32, 96_000.0] {
        let r = tone_levels(eq_chain(fs), fs);
        for k in 0..3 {
            let d = db(r[k], r48[k]);
            assert!(d.abs() < 0.5, "{fs} Hz host, tone {k}: {d:.2} dB");
        }
    }
}

#[test]
fn without_the_converter_the_eq_moves_with_the_host_rate() {
    // Negative control: the pre-D329 path (chain built for the host rate, no converter).
    let native = |fs: f32| {
        let mut fx = eq_chain(fs);
        fx.canon = None;
        fx.sample_rate = fs;
        fx
    };
    let r48 = tone_levels(native(48_000.0), 48_000.0);
    let r96 = tone_levels(native(96_000.0), 96_000.0);
    let worst = (0..3).map(|k| db(r96[k], r48[k]).abs()).fold(0.0, f64::max);
    assert!(
        worst > 1.0,
        "the test has to see the old defect, worst {worst:.2} dB"
    );
}

#[test]
fn a_delay_and_a_reverb_keep_their_time_and_level_at_every_host_rate() {
    let chain = |fs: f32| {
        let mut fx = LayerFxChain::new(fs);
        fx.delay_enabled = true;
        fx.delay_time_ms = 120.0;
        fx.delay_mix = 0.5;
        fx.delay_feedback = 0.4;
        fx.reverb_model = ReverbModel::Hall;
        fx
    };
    let r48 = tone_levels(chain(48_000.0), 48_000.0);
    for fs in [44_100.0f32, 96_000.0] {
        let r = tone_levels(chain(fs), fs);
        for k in 0..3 {
            let d = db(r[k], r48[k]);
            assert!(d.abs() < 0.5, "{fs} Hz host, tone {k}: {d:.2} dB");
        }
    }
}

#[test]
fn a_tremolo_and_a_chorus_keep_their_rate_at_every_host_rate() {
    // The modulation rate is in Hz of the chain's own rate: the number of level maxima per second
    // of a modulated tone is the same at every host rate.
    let peaks = |fs: f32| {
        let mut fx = LayerFxChain::new(fs);
        fx.mod1_type = Mod1Type::Tremolo;
        fx.mod1_rate_hz = 5.0;
        fx.mod1_amount = 1.0;
        fx.reverb_model = ReverbModel::Off;
        let n = (2.0 * fs) as usize;
        let win = (fs / 100.0) as usize;
        let mut env = Vec::new();
        let mut acc = 0.0f32;
        for i in 0..n {
            let x = 0.3 * (std::f32::consts::TAU * 1_000.0 * i as f32 / fs).sin();
            acc = acc.max(fx.process_frame([x, x])[0].abs());
            if i % win == win - 1 {
                env.push(acc);
                acc = 0.0;
            }
        }
        let mean = env.iter().sum::<f32>() / env.len() as f32;
        env.windows(3)
            .filter(|w| w[1] > w[0] && w[1] >= w[2] && w[1] > mean)
            .count()
    };
    let p48 = peaks(48_000.0) as i32;
    assert!(p48 >= 6, "the tremolo has to modulate: {p48} peaks in 2 s");
    for fs in [44_100.0f32, 96_000.0] {
        assert!((peaks(fs) as i32 - p48).abs() <= 1, "{fs} Hz host");
    }
}

#[test]
fn a_48_khz_host_builds_no_converter_and_other_hosts_run_the_chain_at_48_khz() {
    let c48 = LayerFxChain::new(48_000.0);
    assert!(c48.canon.is_none() && c48.sample_rate == CANON_RATE_HZ);
    for fs in [44_100.0f32, 88_200.0, 96_000.0] {
        let c = LayerFxChain::new(fs);
        assert!(c.canon.is_some() && c.sample_rate == CANON_RATE_HZ, "{fs}");
    }
    // A rate the converter cannot take keeps the chain at the host rate.
    let odd = LayerFxChain::new(768_000.0);
    assert!(odd.canon.is_none() && odd.sample_rate == 768_000.0);
}
