//! Response of the percussion path of the B3 processor `0x121E2B`, one value per ring word.
//!
//! Research `docs/research/organ-percussion-response.md`. The bit exact processor runs with the
//! percussion block and a charged envelope; one window word at a time is left non zero. The value
//! of ring word `k` is the line of the run with `DM 0x95241 + k = w` (window 2, the percussion
//! item) over the line of the run with `DM 0x951F1 + k = w` (window 1, the drawbar item) at dry
//! gain 1 and gain word `G = 0`. Needs the OS update file (`NS4_WAVE_TABLES`); skips without it.

#![cfg(test)]

use super::{real_image, BassImage};
use crate::organ::b3_bass_stage::B3BassStage;
use crate::organ::b3_perc_fw::perc_block;

const FS: f64 = 43_402.343_75;
const WINDOW_1: u32 = 0x9_51F1;
const WINDOW_2: u32 = 0x9_5241;
/// Ring words the percussion weights reach (`k = key - 24` of keys 24..=102).
pub(super) const WORDS: u32 = 79;
/// Weight of the probe, in the range of the ARM key weights (the path is linear there).
const PROBE: f32 = 0.04;
/// Samples run and samples skipped before the line is read.
const RUN: usize = 24_000;
const SKIP: usize = 12_000;

/// Hann windowed amplitude at `hz`.
fn line(x: &[f32], hz: f64) -> f64 {
    let (mut re, mut im) = (0.0, 0.0);
    for (n, v) in x.iter().enumerate() {
        let t = n as f64 / x.len() as f64;
        let w = 0.5 - 0.5 * (std::f64::consts::TAU * t).cos();
        let p = std::f64::consts::TAU * hz * n as f64 / FS;
        re += w * f64::from(*v) * p.cos();
        im += w * f64::from(*v) * p.sin();
    }
    4.0 * (re * re + im * im).sqrt() / x.len() as f64
}

/// Line of ring word `k` with only `window + k` set to `weight`. Key `24 + k` is pressed so the
/// generator runs the wheel.
fn run(image: &BassImage, k: u32, window: u32, weight: f32) -> f64 {
    let key = 24 + k as usize;
    let mut stage = B3BassStage::new_b3(image);
    stage.set_registration(&[8; 9], false);
    stage.note_on(key, key as i32);
    let m = stage.machine_mut();
    for i in 0..56 {
        m.wr(WINDOW_1 + i, 0);
    }
    for i in 0..68 {
        m.wr(WINDOW_2 + i, 0);
    }
    for (addr, value) in perc_block(true, false, false) {
        m.wr(addr, value);
    }
    // the gate open keeps the envelope full (it charges instead of decaying)
    m.wr_f(0xB_44C2, 1.0);
    m.wr_f(0xB_44C0, 1.0);
    m.wr_f(0xB_44C9, 0.0);
    m.wr_f(window + k, weight);
    let out = stage.dsp_block(RUN);
    // ring word k sounds note 36 + k
    line(
        &out[SKIP..],
        440.0 * 2f64.powf((f64::from(36 + k) - 69.0) / 12.0),
    )
}

/// The response value of ring word `k`.
fn response(image: &BassImage, k: u32) -> f64 {
    run(image, k, WINDOW_2, PROBE) / run(image, k, WINDOW_1, PROBE)
}

fn table() -> Vec<f64> {
    include_str!("../../../../../docs/research/data/b3-perc-response.csv")
        .lines()
        .skip(1)
        .map(|l| l.split_once(',').unwrap().1.parse().unwrap())
        .collect()
}

/// `NS4_PERC_RESPONSE_OUT=<path>` writes the whole table (how the committed CSV was made).
#[test]
fn the_committed_response_table_matches_the_processor() {
    let Some(image) = real_image() else { return };
    if let Ok(path) = std::env::var("NS4_PERC_RESPONSE_OUT") {
        let rows: String = (0..WORDS)
            .map(|k| format!("{k},{:.5}\n", response(&image, k)))
            .collect();
        std::fs::write(path, format!("ring_word,ratio\n{rows}")).unwrap();
        return;
    }
    let want = table();
    assert_eq!(want.len(), WORDS as usize);
    let mut worst = 0.0f64;
    for k in (0..WORDS).step_by(6).chain([36, 43, WORDS - 1]) {
        let got = response(&image, k);
        worst = worst.max((got / want[k as usize] - 1.0).abs());
    }
    println!("percussion response: max relative error {worst:.2e}");
    assert!(worst < 2e-3, "{worst}");
}

#[test]
fn the_probe_weight_is_in_the_linear_range() {
    let Some(image) = real_image() else { return };
    for k in [12, 36, 60] {
        let per_unit = |w: f32| run(&image, k, WINDOW_2, w) / f64::from(w);
        let small = per_unit(PROBE / 8.0);
        assert!((per_unit(PROBE) / small - 1.0).abs() < 5e-3, "{k}");
        // eight times the probe is outside it: the path saturates
        assert!(per_unit(8.0 * PROBE) / small < 0.95, "{k}");
    }
}
