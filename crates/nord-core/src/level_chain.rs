//! Absolute level chain: which stage of the LLE host path the native core has, and which it lacks.
//!
//! Evidence: `docs/research/absolute-level-chain.md`. The LLE reads the synth voice record
//! (PNO core 2 lane) before FX core 1; FX1 multiplies by the layer fader and the master word and
//! the DAC doubles the result. The native core renders at DAC-fraction scale from the voice on,
//! so it has no lane stage. These helpers pin the stage gains that code or runs prove, so the
//! tests and later comparison tools can share one table instead of re-deriving it (no tool uses it yet).

use crate::piano::downstream::{layer_gain, SMP_RING_SAMPLE_SCALE};

/// FX1 gain from the PNO core 2 voice peak to the FX1 output peak at unity layer level.
///
/// EMPIRICAL: `0.036789 / 0.243210` in one `lle_engine_run --synth-tap` run (Boxxx layer A,
/// `docs/research/lle-synth-layer-gain-path.md` s1, `tools/lle_layer_probe.py law`); one run, six
/// digits. The master word [`FX_MASTER_GAIN_WORD`] is VERIFIED, the 0.811 ratio between the two is not.
const LLE_FX1_UNITY_LAYER_GAIN: f32 = 0.036_789 / 0.243_210;

/// Amplitude ratio in dB.
#[inline]
fn db(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

/// Gain from the synth voice record to the DAC fraction at layer level `v / 127`: the layer fader,
/// the measured FX1 unity gain and the DAC doubling (`x` to `2 x`, VERIFIED in `fx_dac_fraction`).
#[inline]
fn lle_lane_to_dac_gain(level: f32) -> f32 {
    layer_gain(level, true) * LLE_FX1_UNITY_LAYER_GAIN * 2.0
}

/// DAC fraction per `y / 8192` unit and unit voice gain of the SMP ring pushed through the measured
/// FX1 unity gain and the DAC doubling (`SMP_RING_SAMPLE_SCALE * 0.1513 * 2`).
///
/// ASSUMED: the piano takes the same FX1 gain as the synth lane (the piano ring words are VERIFIED,
/// the 0.1513 is one synth run; the piano path may add the `0.3732` word of D49). It lands 0.83 dB
/// over the native default `LEGACY_SAMPLE_SCALE` (0.55).
#[inline]
fn piano_ring_to_dac_scale() -> f32 {
    SMP_RING_SAMPLE_SCALE * lle_lane_to_dac_gain(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::piano::downstream::{fx_dac_fraction, FX_MASTER_GAIN_WORD};
    /// Standard deviation of the census gaps in dB (same source, n = 159).
    const CENSUS_LANE_OVER_NATIVE_SD_DB: f32 = 10.2;

    /// Number of programs of the census.
    const CENSUS_N: f32 = 159.0;

    /// Ratio of the measured FX1 unity gain to the verified master word (`0.1513 / 0.1866`).
    ///
    /// ASSUMED: the missing 0.811 is the master fade-in or the start-up volume
    /// (`docs/research/core-vs-lle-audio.md` s1); no firmware word was found for it.
    #[inline]
    fn fx1_gain_over_master_word() -> f32 {
        LLE_FX1_UNITY_LAYER_GAIN / f32::from_bits(FX_MASTER_GAIN_WORD)
    }

    /// Gap in dB that the FX1 stage alone predicts between the voice record in DAC terms
    /// (`lane + 6.02 dB`, as the census reads it) and a native render at the DAC fraction.
    #[inline]
    fn fx1_predicted_census_gap_db() -> f32 {
        -db(LLE_FX1_UNITY_LAYER_GAIN)
    }

    /// Standard error of the census median in dB (`1.2533 SD / sqrt(n)`, normal approximation).
    #[inline]
    fn census_median_se_db(sd_db: f32) -> f32 {
        1.2533 * sd_db / CENSUS_N.sqrt()
    }

    /// DAC fraction of an FX master float `x` at the verified master word, for stage tables.
    #[inline]
    fn dac_fraction_of_fx_float(x: f32) -> f32 {
        fx_dac_fraction(x)
    }

    #[test]
    fn fx1_unity_gain_is_minus_16_4_db() {
        assert!((db(LLE_FX1_UNITY_LAYER_GAIN) + 16.4).abs() < 0.05);
        assert!((LLE_FX1_UNITY_LAYER_GAIN - 0.1513).abs() < 1e-4);
    }

    #[test]
    fn doc_check_fx1_gain_is_the_master_word_times_a_0_81_factor() {
        let r = fx1_gain_over_master_word();
        assert!((r - 0.811).abs() < 0.01, "{r}");
        assert!(
            r < 1.0,
            "the measured gain sits under the verified master word"
        );
    }

    #[test]
    fn lane_to_dac_is_minus_10_4_db_at_full_fader() {
        let g = lle_lane_to_dac_gain(1.0);
        assert!((db(g) + 10.38).abs() < 0.05, "{}", db(g));
        // the 2x of the DAC is the only part that is not in the 0.1513
        assert!((db(g) - db(LLE_FX1_UNITY_LAYER_GAIN) - 6.02).abs() < 0.01);
    }

    #[test]
    fn lane_to_dac_follows_the_squared_fader() {
        let r = lle_lane_to_dac_gain(67.0 / 127.0) / lle_lane_to_dac_gain(1.0);
        assert!((r - 0.27831).abs() < 1e-4, "{r}");
        assert_eq!(lle_lane_to_dac_gain(0.0), 0.0);
    }

    /// Documentation check: it compares hand-typed constants from `host-scale-taps.md` s1 with the
    /// measured FX1 gain, not engine output. The like-for-like row for the firmware law is the
    /// `x level^2` one (-2.2 dB, about 2 standard errors), so the gap is consistent with FX1, not proven.
    #[test]
    fn doc_check_census_rows_against_the_fx1_prediction() {
        let rows = [("no law", 16.7f32), ("x level", 17.6), ("x level^2", 14.2)];
        let res: Vec<f32> = rows
            .iter()
            .map(|r| r.1 - fx1_predicted_census_gap_db())
            .collect();
        assert!((res[0] - 0.3).abs() < 0.05, "{res:?}");
        assert!((res[1] - 1.2).abs() < 0.05, "{res:?}");
        assert!((res[2] + 2.2).abs() < 0.05, "{res:?}");
        let se = census_median_se_db(11.3); // SD of the x level^2 row, host-scale-taps.md s1
        assert!(
            res[2].abs() > 2.0 * se - 0.3,
            "about two standard errors: {}",
            res[2]
        );
    }

    /// Documentation check: the spread (SD 10.2 dB) dwarfs every residual above.
    #[test]
    fn doc_check_census_spread_is_not_explained_by_a_constant() {
        const { assert!(CENSUS_LANE_OVER_NATIVE_SD_DB / 2.2 > 4.0) };
    }

    #[test]
    fn native_piano_default_is_within_one_db_of_the_ring_through_fx1() {
        use crate::piano::downstream::LEGACY_SAMPLE_SCALE;
        let s = piano_ring_to_dac_scale();
        assert!((s - 0.6052).abs() < 1e-3, "{s}");
        let d = db(s / LEGACY_SAMPLE_SCALE);
        assert!((d - 0.83).abs() < 0.05, "{d}");
    }

    #[test]
    fn dac_fraction_doubles_the_master_scaled_float_and_clips() {
        let w = f32::from_bits(FX_MASTER_GAIN_WORD);
        assert!((dac_fraction_of_fx_float(0.25) - 0.5 * w).abs() < 1e-6);
        let clip = f32::from_bits(crate::piano::downstream::FX_DAC_CLIP_WORD);
        assert!((dac_fraction_of_fx_float(10.0) - clip).abs() < 1e-6);
        assert!((dac_fraction_of_fx_float(-10.0) + clip).abs() < 1e-6);
    }
}
