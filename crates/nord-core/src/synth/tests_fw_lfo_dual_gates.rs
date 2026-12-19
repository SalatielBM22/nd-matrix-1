//! Cutoff LFO depth of A:17 Dual Gates: default law against the firmware law (D207, D326).
//!
//! The hardware clip of the Muziekbundel Bank A video is bright (3 to 8 kHz within 5 dB of the
//! emulator with the firmware law, 27 dB under it with the default law); see
//! `docs/research/dual-gates-cutoff-lfo.md`.

use super::fw_cutoff_env::{fw_lfo_cutoff_hz, fw_lfo_semitones};

/// Layer A of A:17 Dual Gates: Lp24 131 Hz, filter LFO to cutoff amount 0.37 (knob 47 / 127).
const CUTOFF_HZ: f32 = 131.0;
const AMOUNT: f32 = 0.370_078_74;

/// The default engine law `cutoff * (1 + 0.8 amount lfo)` of `render.rs`.
fn default_law_hz(hz: f32, amount: f32, lfo: f32) -> f32 {
    hz * (1.0 + amount * lfo * 0.8)
}

#[test]
fn firmware_law_swings_four_octaves_where_the_default_swings_thirty_percent() {
    let fw_up = fw_lfo_cutoff_hz(CUTOFF_HZ, AMOUNT, 1.0);
    let fw_down = fw_lfo_cutoff_hz(CUTOFF_HZ, AMOUNT, -1.0);
    let def_up = default_law_hz(CUTOFF_HZ, AMOUNT, 1.0);
    let def_down = default_law_hz(CUTOFF_HZ, AMOUNT, -1.0);
    assert!((fw_lfo_semitones(AMOUNT, 1.0) - 47.4).abs() < 0.1);
    assert!(fw_up > 2_000.0 && fw_up < 2_100.0, "{fw_up}");
    assert!(fw_down < 10.0, "{fw_down}");
    assert!((def_up - 169.0).abs() < 1.0 && (def_down - 92.2).abs() < 1.0);
    assert!(
        fw_up / def_up > 11.0,
        "the firmware law opens the filter >11x further"
    );
}
