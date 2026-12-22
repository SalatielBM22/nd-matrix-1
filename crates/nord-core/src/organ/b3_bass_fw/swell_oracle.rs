//! The Swell word `DM 0xB44CD` in the bit exact B3 processor `0x121E2B` (D495, research
//! `docs/research/arm-control-laws.md` s4). Needs the user's OS update file (`NS4_WAVE_TABLES`);
//! the test skips without it.

#![cfg(test)]

use super::perc_oracle::words;
use super::{real_image, BassImage, Machine, B3_INSTALL_DELTA};
use crate::engine::control_laws::b3_swell_gain;
use crate::organ::b3_perc_fw::perc_block;
use crate::organ::swell_word;

/// The B3 swell word the ARM writes for `CC4`.
const SWELL_DM: u32 = 0xB_44CD;
const CALLS: usize = 12_000;

fn render(image: &BassImage, word: f32) -> Vec<f32> {
    let mut m = Machine::new();
    m.load_image(&image.csv);
    m.load_image(B3_INSTALL_DELTA);
    m.set_programs(Some(&image.gen), &image.b3);
    for (w, v) in perc_block(false, false, false) {
        m.wr(w, v);
    }
    for (w, v) in words("off_perc", "on") {
        m.wr(w, v);
    }
    m.wr_f(SWELL_DM, word);
    (0..CALLS).flat_map(|_| m.step()).collect()
}

fn tail_rms(x: &[f32]) -> f64 {
    let t = &x[x.len() / 2..];
    (t.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / t.len() as f64).sqrt()
}

#[test]
fn b3_swell_word_scales_the_keyed_part_over_a_fixed_bleed() {
    let Some(image) = real_image() else { return };
    let (zero, one) = (render(&image, 0.0), render(&image, 1.0));
    assert!(tail_rms(&zero) > 0.0, "the bleed is missing");
    // The law at all 128 pedal values against the two end renders, superposed. The superposition
    // itself is checked against real renders at five values below.
    let mut worst = 0.0f64;
    for v in 0..=127u8 {
        let w = swell_word(v);
        let mix: Vec<f32> = zero
            .iter()
            .zip(&one)
            .map(|(z, f)| z + w * (f - z))
            .collect();
        let measured = tail_rms(&mix) / tail_rms(&one);
        let law = f64::from(b3_swell_gain(w));
        worst = worst.max((20.0 * (law / measured).log10()).abs());
    }
    assert!(worst < 0.001, "max error {worst} dB");
    for v in [8u8, 32, 64, 96, 112] {
        let w = swell_word(v);
        let out = render(&image, w);
        // VERIFIED: out(w) = bleed + w * keyed, sample by sample
        let err: Vec<f32> = out
            .iter()
            .zip(&zero)
            .zip(&one)
            .map(|((o, z), f)| o - (z + w * (f - z)))
            .collect();
        assert!(tail_rms(&err) < 1e-4 * tail_rms(&out), "pedal {v}");
        let measured = tail_rms(&out) / tail_rms(&one);
        let law = f64::from(b3_swell_gain(w));
        assert!(
            (20.0 * (law / measured).log10()).abs() < 0.01,
            "pedal {v}: {law} {measured}"
        );
    }
}
