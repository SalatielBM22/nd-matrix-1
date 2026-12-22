//! Consumer of the percussion words: the B3 processor `0x121E2B` with a charged envelope.
//!
//! Research `docs/research/organ-percussion-consumer.md` (D465). The envelope `DM 0xB44B4` must be
//! charged (gate `DM 0xB44C2` positive) before the key-down, as on the instrument between keys;
//! `perc_oracle` never did, which is why it heard no percussion. Needs the OS update file
//! (`NS4_WAVE_TABLES`); the tests skip without it.

#![cfg(test)]

use super::perc_oracle::words;
use super::{real_image, BassImage, Machine, B3_INSTALL_DELTA};
use crate::organ::b3_perc_fw::perc_block;
use crate::organ::percussion_fw_env::{CHARGE, DECAY_FAST, DECAY_SLOW, SOFT_WORD_GAIN};

const ENV: u32 = 0xB_44B4;
const GATE: u32 = 0xB_44C2;
/// Weight word of note 60 (`0x95241 + 60 - 24`); the 3rd harmonic sits 7 above it.
const WEIGHT: u32 = 0x9_5241 + 36;
const FS: f64 = 43_402.343_75;
/// Charge calls before the key-down (2 frames each): 11 time constants of the charge.
const CHARGE_CALLS: usize = 6_000;
const CALLS: usize = 10_000;
/// Frozen envelope (`e = 1` stays): decay pole 1 and offset 0.
const FREEZE: [(u32, u32); 2] = [(0xB_44B8, 0x3F80_0000), (0xB_44BC, 0)];

struct Case<'a> {
    block: (bool, bool, bool),
    words: &'a str,
    /// Written after the key-down words.
    pokes: Vec<(u32, u32)>,
}

impl Case<'_> {
    fn frozen(block: (bool, bool, bool), pokes: &[(u32, u32)]) -> Case<'static> {
        Case {
            block,
            words: "second",
            pokes: [&FREEZE[..], pokes].concat(),
        }
    }

    /// The machine charged and keyed; the output and `DM 0xB44B4` after each call.
    fn run(&self, image: &BassImage, calls: usize) -> (Vec<f32>, Vec<f32>) {
        let mut m = Machine::new();
        m.load_image(&image.csv);
        m.load_image(B3_INSTALL_DELTA);
        m.set_programs(Some(&image.gen), &image.b3);
        for (w, v) in perc_block(self.block.0, self.block.1, self.block.2) {
            m.wr(w, v);
        }
        m.wr(GATE, 1.0f32.to_bits());
        for _ in 0..CHARGE_CALLS {
            m.step();
        }
        for (w, v) in words(self.words, "on")
            .into_iter()
            .chain(self.pokes.clone())
        {
            m.wr(w, v);
        }
        let (mut out, mut env) = (Vec::new(), Vec::new());
        for _ in 0..calls {
            out.extend(m.step());
            env.push(m.rd_f(ENV));
        }
        (out, env)
    }

    /// Output minus the output with the weight word of the partial zeroed, after the transient.
    fn partial(&self, image: &BassImage, weight: u32) -> Vec<f32> {
        let on = self.run(image, CALLS).0;
        let mut muted = Case {
            pokes: self.pokes.clone(),
            ..*self
        };
        muted.pokes.push((weight, 0));
        let off = muted.run(image, CALLS).0;
        on.iter()
            .zip(&off)
            .map(|(a, b)| a - b)
            .skip(4_000)
            .collect()
    }
}

fn rms(x: &[f32]) -> f64 {
    (x.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / x.len() as f64).sqrt()
}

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

#[test]
fn the_envelope_word_follows_the_affine_law_of_the_block() {
    let Some(image) = real_image() else { return };
    for (fast, pole) in [(false, DECAY_SLOW), (true, DECAY_FAST)] {
        let case = Case {
            block: (true, fast, false),
            words: "second",
            pokes: vec![],
        };
        let env = case.run(&image, 25_000).1;
        let (a, b) = (
            f64::from(f32::from_bits(pole.0)),
            f64::from(f32::from_bits(pole.1)),
        );
        let (mut e, mut worst) = (1.0f64, 0.0f64);
        for got in env {
            for _ in 0..2 {
                e = (a * e + b).clamp(-1.0, 1.0);
            }
            worst = worst.max((e - f64::from(got)).abs());
        }
        println!("fast {fast}: max error {worst:.2e}");
        assert!(worst < 1e-3, "fast {fast}: {worst}");
    }
}

#[test]
fn the_gate_charges_the_envelope_with_b6_and_ba_and_without_ba_it_stays_silent() {
    let Some(image) = real_image() else { return };
    let mut m = Machine::new();
    m.load_image(&image.csv);
    m.load_image(B3_INSTALL_DELTA);
    m.set_programs(Some(&image.gen), &image.b3);
    for (w, v) in perc_block(true, false, false) {
        m.wr(w, v);
    }
    m.wr(GATE, 1.0f32.to_bits());
    let (a, b) = (
        f64::from(f32::from_bits(CHARGE.0)),
        f64::from(f32::from_bits(CHARGE.1)),
    );
    let mut e = 0.0f64;
    for _ in 0..300 {
        m.step();
        for _ in 0..2 {
            e = (a * e + b).clamp(-1.0, 1.0);
        }
    }
    assert!((f64::from(m.rd_f(ENV)) - e).abs() < 1e-4, "{e}");
    m.wr(0xB_44BA, 0);
    m.wr(ENV, 0);
    for _ in 0..300 {
        m.step();
    }
    assert_eq!(m.rd_f(ENV), 0.0);
}

#[test]
fn the_partial_is_the_2nd_or_3rd_harmonic_of_the_key() {
    let Some(image) = real_image() else { return };
    let f0 = 261.625_6;
    for (words, weight, harmonic) in [("second", WEIGHT, 2.0), ("third", WEIGHT + 7, 3.0)] {
        let case = Case {
            words,
            ..Case::frozen((true, false, false), &[])
        };
        let d = case.partial(&image, weight);
        let main = line(&d, harmonic * f0);
        for k in [1.0, 2.0, 3.0, 4.0] {
            assert!(
                k == harmonic || line(&d, k * f0) < 0.05 * main,
                "{words} H{k}"
            );
        }
    }
}

#[test]
fn b44be_scales_the_partial_linearly_and_b44c0_does_not_touch_it() {
    let Some(image) = real_image() else { return };
    let blk = (true, false, false);
    let base = rms(&Case::frozen(blk, &[]).partial(&image, WEIGHT));
    for (poke, want) in [
        ((0xB_44BE, 0x3E32_3278), 0.5),
        ((0xB_44C0, 0x3F80_0000), 1.0),
    ] {
        let got = rms(&Case::frozen(blk, &[poke]).partial(&image, WEIGHT)) / base;
        assert!((got - want).abs() < 2e-3, "{poke:?} {got}");
    }
}

#[test]
fn the_speed_and_level_blocks_give_the_native_level_ratios() {
    let Some(image) = real_image() else { return };
    let level = |fast, soft| rms(&Case::frozen((true, fast, soft), &[]).partial(&image, WEIGHT));
    let base = level(false, false);
    for ((fast, soft), want) in [
        ((true, false), 1.45),
        ((false, true), 0.3337),
        ((true, true), 0.4838),
    ] {
        let got = level(fast, soft) / base;
        assert!((got - want).abs() < 2e-3, "{fast} {soft} {got}");
    }
}

#[test]
fn b44eb_is_a_flat_gain_of_1_447() {
    let Some(image) = real_image() else { return };
    let weight_bits = words("second", "on")
        .into_iter()
        .find(|x| x.0 == WEIGHT)
        .map(|x| x.1)
        .expect("note 60 weight");
    for k in [12u32, 24, 36, 48, 60] {
        let level = |eb: u32| {
            let at = 0x9_5241 + k;
            // the note 60 weight moved to wheel `k`
            let pokes = [(WEIGHT, 0), (at, weight_bits), (0xB_44EB, eb)];
            rms(&Case::frozen((true, false, false), &pokes).partial(&image, at))
        };
        let got = level(0x3F80_0000) / level(0);
        assert!((got - f64::from(SOFT_WORD_GAIN)).abs() < 0.015, "{k} {got}");
    }
}
