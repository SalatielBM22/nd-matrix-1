//! Firmware cutoff law of the Ladder24 stage `0x12549D` (`SynthLayer::fw_ladder_law`, default on since D276).
//!
//! The ladder takes no tangent coefficient: its cutoff position is the strip table value `R` read
//! as a float `0..1` ([`super::LadderCoefs::from_strip_r`]), and for a ladder layer the pass maps
//! the panel cutoff index (`knob`, one semitone per step from 13.75 Hz) to the **linear ramp**
//! `R = 0.36083 + 0.0079301 (knob - 52)`, not to `tan(pi fc / 2F)` like every other stage
//! (`fw_cutoff_env::fw_stage_r_of_knob`, D207). Through the coefficient rows that position puts
//! the section pole at `2F ln(1 / -c) / (2 pi)`, which follows the exponential law of the other
//! stages to within `0.95 .. 1.20` ([`pole_hz_of_position`], tests below).
//!
//! The default engine feeds the ladder with the pole-matching `LadderCoefs::from_r` (host Hz =
//! pole, ASSUMED) and multiplies the cutoff by the fitted type factor 0.8 (`p_type.rs`). This law
//! replaces both: the Hz cutoff of the panel goes to the knob (`13.75 * 2^(knob / 12)`, VERIFIED
//! within 0.6 % in `R`, `fw_cutoff_env.rs`), the knob to the ramp position, and the type factor is
//! 1.0. Evidence and clip rescore: `docs/research/synth-filter-open-facts.md`.

use super::fw_cutoff_env::{fw_stage_r_of_knob, FW_CUTOFF_KNOB0_HZ, FW_STAGE_RATE_HZ};
use super::fw_ladder_tables::ROW2;

/// Highest cutoff knob of the panel table (`13.75 * 2^(117 / 12)` = 11.8 kHz, `fw_cutoff_env.rs`).
pub const LADDER_KNOB_MAX: f32 = 117.0;

/// Panel cutoff knob (semitones above 13.75 Hz) of a cutoff in Hz, clamped to `0..=117`.
///
/// VERIFIED: inverse of `fw_cutoff_hz_of_knob` (17 oracle base knobs, `R` within 0.6 %).
#[inline]
pub fn knob_of_hz(hz: f32) -> f32 {
    if !hz.is_finite() || hz <= FW_CUTOFF_KNOB0_HZ {
        return 0.0;
    }
    (12.0 * (hz / FW_CUTOFF_KNOB0_HZ).log2()).clamp(0.0, LADDER_KNOB_MAX)
}

/// Cutoff position (`DM(-30)`, float `0..1`) the pass writes for a ladder layer at `hz`.
///
/// VERIFIED (D207, 4 knobs on the 80s Sci-Fi ladder, `R` 0.186, 0.424, 0.591, 0.742 = the ramp at
/// index `knob - 52`).
#[inline]
pub fn ladder_position_of_hz(hz: f32) -> f32 {
    fw_stage_r_of_knob(knob_of_hz(hz), true)
}

/// [`ladder_position_of_hz`] without the panel clamp at knob 117: the ramp itself clips, so the
/// steeper top words (knobs 118..=127, `--synth-knob-words`) keep their position.
#[inline]
pub fn ladder_position_of_word_hz(hz: f32) -> f32 {
    let knob = (12.0 * (hz.max(FW_CUTOFF_KNOB0_HZ) / FW_CUTOFF_KNOB0_HZ).log2()).min(200.0);
    fw_stage_r_of_knob(knob, true)
}

/// Section pole frequency in Hz (at the stage rate `2F`) of a cutoff position: `-c = exp(-2 pi
/// f / 2F)` with `c` the row 2 coefficient interpolated at `p`.
///
/// VERIFIED (arithmetic on the committed row 2 table, `synth-ladder-coef-table.csv`).
pub fn pole_hz_of_position(p: f32) -> f32 {
    let x = p.clamp(0.0, 0.992) * 128.0;
    let i = x as usize;
    let fr = x - i as f32;
    let c = f32::from_bits(ROW2[i]) * (1.0 - fr) + f32::from_bits(ROW2[i + 1]) * fr;
    let pole = (-c).max(1e-9);
    -pole.ln() / (2.0 * std::f32::consts::PI) * FW_STAGE_RATE_HZ
}

/// Default scale of the section pole of the firmware position (D337): `48000 / 2F = 0.553`.
///
/// EMPIRICAL: the D276 law was accepted on the hardware clips (`synth_phat3`, `synth_80s`,
/// `synth_leaky`) while the coefficients written for the stage rate `2F` ran once per 48 kHz
/// host sample, which plays every section pole at `48000 / 2F` of the firmware pole. Applying the
/// same factor to the pole matched at the host rate reproduces the 48 kHz render at every rate
/// (clip scores equal to 0.01, `docs/research/boxxx-ladder-rate-default.md`). The exact pole
/// (scale 1.0, `--synth-ladder-rate`) is the firmware value (ARM row 2 table) but brightens
/// `synth_leaky` by 2 to 3 dB at 1.5 to 8 kHz (a second, unidentified error: ASSUMED).
pub const COMPAT_POLE_SCALE: f32 = 48_000.0 / FW_STAGE_RATE_HZ;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compat_pole_scale_is_the_48k_stage_rate_ratio() {
        assert!(
            (COMPAT_POLE_SCALE - 0.5530).abs() < 1e-3,
            "{COMPAT_POLE_SCALE}"
        );
    }

    #[test]
    fn knob_of_hz_inverts_the_panel_table() {
        for knob in [0.0f32, 12.0, 52.0, 81.0, 117.0] {
            let hz = FW_CUTOFF_KNOB0_HZ * (knob / 12.0).exp2();
            assert!((knob_of_hz(hz) - knob).abs() < 1e-3, "{knob}");
        }
        assert_eq!(knob_of_hz(1.0), 0.0);
        assert_eq!(knob_of_hz(f32::NAN), 0.0);
        assert_eq!(knob_of_hz(1.0e6), LADDER_KNOB_MAX);
    }

    #[test]
    fn word_position_equals_the_panel_position_up_to_117_and_goes_on_above() {
        for hz in [20.0f32, 277.0, 2_000.0, 11_000.0] {
            assert_eq!(ladder_position_of_word_hz(hz), ladder_position_of_hz(hz));
        }
        assert!(ladder_position_of_word_hz(20_000.0) > ladder_position_of_hz(20_000.0));
        assert!(ladder_position_of_word_hz(f32::NAN) >= 0.0);
    }

    #[test]
    fn position_is_the_linear_ramp_of_the_knob() {
        // knob 52 is the ramp base 0.36083, knob 81 the 80s Sci-Fi oracle tap 0.5908 (D207)
        let hz52 = FW_CUTOFF_KNOB0_HZ * (52.0f32 / 12.0).exp2();
        assert!((ladder_position_of_hz(hz52) - 0.36083).abs() < 1e-4);
        let hz81 = FW_CUTOFF_KNOB0_HZ * (81.0f32 / 12.0).exp2();
        assert!((ladder_position_of_hz(hz81) - 0.5908).abs() < 2e-4);
        // the other stages read the exponential law: 0.054 at knob 81
        assert!(fw_stage_r_of_knob(81.0, false) < 0.06);
    }

    /// Section pole over the panel law, knobs 52..=100: the table the research note prints
    /// (0.974 at 52, 1.000 at 80, 1.034 at 100); outside it 0.947 (knob 20) and 1.198 (knob 117).
    /// Below knob 12 the ramp reaches 0 (knob 6.5) and the pole stalls at 0.72 of the panel (knob 6).
    /// Knobs 0 to 127 of this ratio: `data/boxxx_synth_level_decomposition.json`, `pole_over_panel_by_knob`.
    #[test]
    fn pole_follows_the_panel_law_within_a_few_percent_in_the_useful_range() {
        for (knob, lo, hi) in [
            (6.0f32, 0.70, 0.75),
            (12.0, 0.93, 0.95),
            // Boxxx (A:28) layer A: panel 35 Hz = knob 16
            (16.0, 0.93, 0.96),
            (20.0, 0.93, 0.96),
            (52.0, 0.96, 0.99),
            (80.0, 0.99, 1.01),
            (100.0, 1.02, 1.05),
            (117.0, 1.18, 1.22),
        ] {
            let panel = FW_CUTOFF_KNOB0_HZ * (knob / 12.0).exp2();
            let ratio = pole_hz_of_position(ladder_position_of_hz(panel)) / panel;
            assert!((lo..=hi).contains(&ratio), "knob {knob}: {ratio}");
        }
    }
}
