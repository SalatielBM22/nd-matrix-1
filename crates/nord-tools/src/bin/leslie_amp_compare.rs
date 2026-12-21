//! Head-to-head comparison of the oracle-exact firmware Leslie (`FwLeslieE40`, `0x1256AD` +
//! `0x1237F8`, optionally with the 370-tap SHARC+ FIR0 tail via `NS4_LESLIE_TAIL`) against the
//! native engine rotary (`OrganLayer::process_external_rotary`) and native `LayerFxChain`
//! (`fx.rs`: `ToRotary`, `Twin`, `JC`, `Small`, engine vs firmware amp stage) on identical input.
//!
//! No firmware bytes are embedded. Run with:
//! `NS4_LESLIE_TAIL=/path/to/leslie_tail.bin CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 run --release -p nord-tools --bin leslie_amp_compare`

use nord_core::fx::fw_leslie_tail::TailTaps;
use nord_core::fx::{AmpCabinet, FirmwareFx, FwLeslieE40, LayerFxChain, RingAdvance};
use nord_core::organ::{OrganLayer, RotarySpeed};
use nord_tools::leslie_probe::{am_depth, block_rms, envelope_peak, speed_words, FS_DSP};
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

const BANDS: [(&str, f64, f64); 5] = [
    ("sub", 20.0, 100.0),
    ("low", 100.0, 400.0),
    ("mid", 400.0, 2000.0),
    ("pres", 2000.0, 8000.0),
    ("bril", 8000.0, 16000.0),
];

/// Held organ chord (C3+G3+C4+E4+G4) with rich tonewheel harmonics up to ~10 kHz.
fn build_chord(n: usize, fs: f64) -> Vec<f32> {
    let notes = [130.8128, 196.0, 261.6256, 329.6276, 392.0];
    // Drawbar-like harmonic multipliers (16', 8', 5 1/3', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1')
    // plus upper harmonics so 2..16 kHz bands carry real energy for direct filter comparison.
    let harms: [(f64, f64); 12] = [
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
    let mut x = vec![0.0f32; n];
    let norm = 0.07f64;
    for (i, out) in x.iter_mut().enumerate() {
        let t = i as f64 / fs;
        let mut s = 0.0f64;
        for &f0 in &notes {
            for &(m, a) in &harms {
                let f = f0 * m;
                if f < fs * 0.45 {
                    s += a * (TAU * f * t).sin();
                }
            }
        }
        *out = (s * norm) as f32;
    }
    x
}

fn db(v: f64) -> f64 {
    20.0 * (v.max(1e-12)).log10()
}

fn rms_f64(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len().max(1) as f64).sqrt()
}

fn stereo_width(l: &[f32], r: &[f32]) -> f64 {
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

/// Real FFT-free Hann-windowed power spectrum by DFT bin summation on a short window.
fn band_energies_db(x: &[f32], fs: f64) -> [f64; 5] {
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

struct Metrics {
    name: &'static str,
    rms_db: f64,
    peak_db: f64,
    width: f64,
    bands_db: [f64; 5],
    am_l: f64,
    rate_l: f64,
    p2p_db_l: f64,
}

fn measure(name: &'static str, l: &[f32], r: &[f32], fs: f64) -> Metrics {
    let n = l.len();
    let mono: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (*a + *b)).collect();
    let rms_db = db(rms_f64(&mono));
    let peak = mono.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    let env = block_rms(l);
    let env_fs = fs / nord_tools::leslie_probe::BLOCK as f64;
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

fn run_fw(
    x: &[f32],
    skip: usize,
    ring: RingAdvance,
    tail: Option<Arc<TailTaps>>,
    words: [u32; 3],
    drive: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut l = FwLeslieE40::with_ring(ring);
    l.set_tail(tail);
    l.set_speed_words(words);
    l.set_drive(drive);
    let (mut ol, mut or) = (
        Vec::with_capacity(x.len() - skip),
        Vec::with_capacity(x.len() - skip),
    );
    for (i, &s) in x.iter().enumerate() {
        let [a, b] = l.process(s, 0.0);
        if i >= skip {
            ol.push(a);
            or.push(b);
        }
    }
    (ol, or)
}

fn run_native_rotary(
    x: &[f32],
    skip: usize,
    fs: f32,
    speed: RotarySpeed,
    close_mic: bool,
    drive: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut o = OrganLayer::new(fs);
    o.rotary_speed = speed;
    o.rotary_stop_mode = speed == RotarySpeed::Stop;
    o.rotary_close_mic = close_mic;
    o.rotary_drive = drive;
    o.rotary_drive_scaled = false;
    // Warm up rotor speed so slow/fast/stop comparisons measure steady state
    // (ARM ramp: horn 1.04 s, rotor 5.67 s slow->fast; rotor 0.34 s slow->stop).
    let warmup = match speed {
        RotarySpeed::Slow => 0,
        RotarySpeed::Stop => (1.0 * f64::from(fs)) as usize,
        RotarySpeed::Fast => (6.5 * f64::from(fs)) as usize,
    };
    for _ in 0..warmup {
        let _ = o.process_external_rotary(0.0);
    }
    let (mut ol, mut or) = (
        Vec::with_capacity(x.len() - skip),
        Vec::with_capacity(x.len() - skip),
    );
    for (i, &s) in x.iter().enumerate() {
        let [a, b] = o.process_external_rotary(s);
        if i >= skip {
            ol.push(a);
            or.push(b);
        }
    }
    (ol, or)
}

fn run_fx(
    x: &[f32],
    skip: usize,
    fs: f32,
    cab: AmpCabinet,
    drive: f32,
    fw_amp: bool,
) -> (Vec<f32>, Vec<f32>) {
    let mut fx = LayerFxChain::new_native(fs);
    fx.amp_cabinet = cab;
    fx.amp_variation = false;
    fx.drive_amount = drive;
    let opts = FirmwareFx {
        amp: fw_amp,
        eq: false,
        compressor: false,
        ..Default::default()
    };
    fx.firmware_fx = opts;
    let (mut ol, mut or) = (
        Vec::with_capacity(x.len() - skip),
        Vec::with_capacity(x.len() - skip),
    );
    for (i, &s) in x.iter().enumerate() {
        let [a, b] = fx.process_frame([s, s]);
        if i >= skip {
            ol.push(a);
            or.push(b);
        }
    }
    (ol, or)
}

fn print_row(m: &Metrics) {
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

fn main() {
    let tail = TailTaps::from_env();
    println!("NS4_LESLIE_TAIL loaded: {}", tail.is_some());
    let secs = 4.0;
    let skip_s = 1.0;
    let n = (secs * FS_DSP) as usize;
    let skip = (skip_s * FS_DSP) as usize;
    let x = build_chord(n, FS_DSP);
    let slow = speed_words(0.73, 0.80);
    let fast = speed_words(6.4, 7.0);

    println!(
        "{:<22} {:>6} {:>6} {:>5} | {:>6} {:>6} {:>6} {:>6} {:>6} | {:>5} {:>5} {:>5}",
        "case", "rms", "peak", "width", "sub", "low", "mid", "pres", "bril", "amL", "hzL", "p2pL"
    );
    let (dry_l, dry_r) = (x[skip..].to_vec(), x[skip..].to_vec());
    print_row(&measure("dry_input", &dry_l, &dry_r, FS_DSP));

    let mut fw_slow_m = None;
    let mut fw_fast_m = None;
    if tail.is_some() {
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), [0; 3], 0.0);
        print_row(&measure("fw_adv_tail_stop", &l, &r, FS_DSP));
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), slow, 0.0);
        let m = measure("fw_adv_tail_slow", &l, &r, FS_DSP);
        print_row(&m);
        fw_slow_m = Some(m);
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), fast, 0.0);
        let m = measure("fw_adv_tail_fast", &l, &r, FS_DSP);
        print_row(&m);
        fw_fast_m = Some(m);
        let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, tail.clone(), fast, 0.5);
        print_row(&measure("fw_adv_tail_fast_d05", &l, &r, FS_DSP));
    }

    let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, None, slow, 0.0);
    print_row(&measure("fw_adv_notail_slow", &l, &r, FS_DSP));
    let (l, r) = run_fw(&x, skip, RingAdvance::ADVANCE, None, fast, 0.0);
    print_row(&measure("fw_adv_notail_fast", &l, &r, FS_DSP));
    let (l, r) = run_fw(&x, skip, RingAdvance::PASS_RESET8, None, slow, 0.0);
    print_row(&measure("fw_reset8_slow", &l, &r, FS_DSP));

    let fs = FS_DSP as f32;
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Stop, false, 0.0);
    print_row(&measure("nat_rot_stop_norm", &l, &r, FS_DSP));
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Slow, false, 0.0);
    let nat_slow_m = measure("nat_rot_slow_norm", &l, &r, FS_DSP);
    print_row(&nat_slow_m);
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Fast, false, 0.0);
    let nat_fast_m = measure("nat_rot_fast_norm", &l, &r, FS_DSP);
    print_row(&nat_fast_m);
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Slow, true, 0.0);
    print_row(&measure("nat_rot_slow_close", &l, &r, FS_DSP));
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Fast, true, 0.0);
    print_row(&measure("nat_rot_fast_close", &l, &r, FS_DSP));
    let (l, r) = run_native_rotary(&x, skip, fs, RotarySpeed::Fast, false, 0.5);
    print_row(&measure("nat_rot_fast_d05", &l, &r, FS_DSP));

    // Native FX rack amp comparisons (note: ToRotary must be pass-through)
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::ToRotary, 0.0, false);
    print_row(&measure("fx_to_rotary_d0", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::ToRotary, 0.5, false);
    print_row(&measure("fx_to_rotary_d05", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Twin, 0.0, false);
    print_row(&measure("fx_twin_eng_d0", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Twin, 0.0, true);
    print_row(&measure("fx_twin_fw_d0", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Twin, 0.5, false);
    print_row(&measure("fx_twin_eng_d05", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Twin, 0.5, true);
    print_row(&measure("fx_twin_fw_d05", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Jc, 0.0, false);
    print_row(&measure("fx_jc_eng_d0", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Jc, 0.0, true);
    print_row(&measure("fx_jc_fw_d0", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Small, 0.0, false);
    print_row(&measure("fx_small_eng_d0", &l, &r, FS_DSP));
    let (l, r) = run_fx(&x, skip, fs, AmpCabinet::Small, 0.0, true);
    print_row(&measure("fx_small_fw_d0", &l, &r, FS_DSP));

    if let (Some(fs_m), Some(ff_m)) = (fw_slow_m, fw_fast_m) {
        println!("\n=== Per-band delta: native_rotary - fw_adv_tail (dB) ===");
        println!(
            "slow: rms {:+.2}, sub {:+.2}, low {:+.2}, mid {:+.2}, pres {:+.2}, bril {:+.2}",
            nat_slow_m.rms_db - fs_m.rms_db,
            nat_slow_m.bands_db[0] - fs_m.bands_db[0],
            nat_slow_m.bands_db[1] - fs_m.bands_db[1],
            nat_slow_m.bands_db[2] - fs_m.bands_db[2],
            nat_slow_m.bands_db[3] - fs_m.bands_db[3],
            nat_slow_m.bands_db[4] - fs_m.bands_db[4],
        );
        println!(
            "fast: rms {:+.2}, sub {:+.2}, low {:+.2}, mid {:+.2}, pres {:+.2}, bril {:+.2}",
            nat_fast_m.rms_db - ff_m.rms_db,
            nat_fast_m.bands_db[0] - ff_m.bands_db[0],
            nat_fast_m.bands_db[1] - ff_m.bands_db[1],
            nat_fast_m.bands_db[2] - ff_m.bands_db[2],
            nat_fast_m.bands_db[3] - ff_m.bands_db[3],
            nat_fast_m.bands_db[4] - ff_m.bands_db[4],
        );
    }

    // FIR0 impulse response comparison across bands
    println!("\n=== FIR0 impulse response (dB energy per band, 4096 samples) ===");
    let mut imp = vec![0.0f32; 4096];
    imp[64] = 1.0;
    let print_ir = |label: &'static str, l: &[f32], r: &[f32]| {
        let mono: Vec<f32> = l.iter().zip(r).map(|(a, b)| 0.5 * (*a + *b)).collect();
        let e: f64 = mono.iter().map(|v| f64::from(*v).powi(2)).sum();
        let b = band_energies_db(&mono, FS_DSP);
        println!(
            "{:<22} E={:7.2} dB | sub {:6.1} low {:6.1} mid {:6.1} pres {:6.1} bril {:6.1}",
            label,
            10.0 * e.max(1e-24).log10(),
            b[0],
            b[1],
            b[2],
            b[3],
            b[4]
        );
    };
    if tail.is_some() {
        let (l, r) = run_fw(&imp, 0, RingAdvance::ADVANCE, tail, [0; 3], 0.0);
        print_ir("ir_fw_adv_tail", &l, &r);
    }
    let (l, r) = run_fw(&imp, 0, RingAdvance::ADVANCE, None, [0; 3], 0.0);
    print_ir("ir_fw_adv_notail", &l, &r);
    let (l, r) = run_fw(&imp, 0, RingAdvance::PASS_RESET8, None, [0; 3], 0.0);
    print_ir("ir_fw_reset8", &l, &r);
    let (l, r) = run_native_rotary(&imp, 0, fs, RotarySpeed::Stop, false, 0.0);
    print_ir("ir_nat_rot_norm", &l, &r);
    let _ = PI;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chord_and_band_measurement_are_finite_and_deterministic() {
        let x = build_chord(16384, FS_DSP);
        assert_eq!(x.len(), 16384);
        assert!(x.iter().all(|v| v.is_finite()));
        let b = band_energies_db(&x, FS_DSP);
        assert!(b.iter().all(|v| v.is_finite()));
        assert!(
            b[1] > -40.0 && b[3] > -50.0,
            "chord lacks low/pres energy: {b:?}"
        );
    }
}
