//! The range of the DSP's LFO stage (opt-in `--synth-lfo-unipolar`, `docs/research/synth-lfo-output.md`).
//!
//! PNO core 2 writes `DM(0xC1E37) = smooth(wave + 1) / 4` (Q31) with a bipolar wave, so the LFO
//! word runs `0..=0.5` and the cutoff term `512 * depth * lfo` only opens the filter from the
//! knob's cutoff: `0..=128 amount` semitones. The default law centres it on the knob and swings
//! `+/-128 amount` (`fw_cutoff_env.rs`, D326).

use super::fw_cutoff_env::{fw_hz_of_r, FW_LFO_DEPTH_FULL, FW_LFO_SEMITONES_PER_UNIT, FW_R_CLIP};

/// VERIFIED: the LFO word for a wave value `wave` in `-1..=1`, as a Q31 fraction. Code at pc
/// `0x1272a0..0x12732d` (offset word `DM(0xC13A9) = 1.0`, `FIX .. BY 29`) and the four probed
/// phases of `data/synth-lfo-output.csv` (`tools/lle_lfo_output.py`), max error 6.4e-6 of full scale (0.5).
pub fn fw_lfo_word(wave: f32) -> f32 {
    (1.0 + wave.clamp(-1.0, 1.0)) * 0.25
}

/// Semitones the DSP's LFO adds to the cutoff for a `kLFOAmt` knob `amount` (0..1).
pub(super) fn unipolar_semitones(amount: f32, wave: f32) -> f32 {
    FW_LFO_SEMITONES_PER_UNIT * (FW_LFO_DEPTH_FULL * amount.clamp(0.0, 1.0)) * fw_lfo_word(wave)
}

/// Cutoff in Hz after the unipolar LFO term, capped at the `R` clip.
pub(super) fn unipolar_cutoff_hz(hz: f32, amount: f32, wave: f32) -> f32 {
    (hz * (unipolar_semitones(amount, wave) / 12.0).exp2()).min(fw_hz_of_r(FW_R_CLIP))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_matches_the_probed_triangle() {
        let csv = include_str!("../../../../docs/research/data/synth-lfo-output.csv");
        let mut rows = 0;
        for line in csv.lines().skip(1) {
            let (phase, word) = line.split_once(',').unwrap();
            let phase = u32::from_str_radix(phase, 16).unwrap();
            let word = u32::from_str_radix(word, 16).unwrap();
            // the triangle stage `0x12538C`: `2 |phase + 2^30| - 1` of the signed phase
            let x = f64::from(phase.wrapping_add(1 << 30) as i32) / f64::from(1u32 << 31);
            let wave = (2.0 * x.abs() - 1.0) as f32;
            let want = f64::from(word) / f64::from(1u32 << 31);
            assert!((f64::from(fw_lfo_word(wave)) - want).abs() < 1e-5, "{line}");
            rows += 1;
        }
        assert_eq!(rows, 4);
    }

    #[test]
    fn a_layer_renders_brighter_only_with_the_flag() {
        use crate::synth::{LfoDestination, SynthLayer};
        // share of the energy in the first difference: a level change alone leaves it equal
        let brightness = |unipolar| {
            let mut s = SynthLayer::new(48_000.0);
            s.fw_lfo_unipolar = unipolar;
            s.lfo_dest = LfoDestination::FilterCutoff;
            s.lfo_amount = 0.4;
            s.lfo_rate_hz = 4.0;
            s.cutoff_hz = 131.0;
            s.note_on(60, 100);
            let x: Vec<f32> = (0..48_000).map(|_| s.render_frame()[0]).collect();
            let high: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
            high / x.iter().map(|v| v * v).sum::<f32>()
        };
        let (unipolar, centred) = (brightness(true), brightness(false));
        assert!(unipolar > centred, "{unipolar} {centred}");
    }

    #[test]
    fn the_term_only_opens_the_filter_and_peaks_where_the_default_does() {
        assert_eq!(unipolar_semitones(0.37, -1.0), 0.0);
        let top = unipolar_semitones(0.37, 1.0);
        assert!((top - 128.0 * 0.37).abs() < 1e-3, "{top}");
        let default_top = super::super::fw_cutoff_env::fw_lfo_semitones(0.37, 1.0);
        assert!((top - default_top).abs() < 1e-3);
        let hz = super::super::fw_cutoff_env::fw_cutoff_hz_of_knob(39.0);
        assert_eq!(unipolar_cutoff_hz(hz, 0.37, -1.0), hz);
        assert!(unipolar_cutoff_hz(hz, 0.37, 0.0) > 3.9 * hz);
    }
}
