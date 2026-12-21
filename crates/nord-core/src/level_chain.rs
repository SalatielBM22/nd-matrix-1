//! Absolute level chain: which stage of the LLE host path the native core has, and which it lacks.
//!
//! Evidence: `docs/research/fx1-stage-gains.md` (and the earlier `absolute-level-chain.md`). The
//! LLE reads the synth voice record (PNO core 2 lane) before FX core 1; FX1 multiplies it by two
//! per-bus words that the ARM writes, by the layer fader and by the master word, and the DAC doubles
//! the result. The native core renders at DAC-fraction scale from the voice on, so it has no lane
//! stage. These helpers pin the stage gains that runs prove, so the tests and later comparison tools
//! can share one table instead of re-deriving it (no tool uses it yet).

use crate::piano::downstream::{layer_gain, FX_MASTER_GAIN_WORD, SMP_RING_SAMPLE_SCALE};

/// The two FX core 1 records that share each synth bus (rows `2..4` and `7..9` of
/// `DM(0xC2780 + 15 i)`), at layer fader 1.0.
///
/// VERIFIED: words written by the ARM boot (boot log of six factory programs); the bus gain is
/// their product, checked by `tools/fx1_bus_gains.py` on `sharc-org` (0.8124, image state 0.9999)
/// and by poking each word in `lle_engine_run`; 27 of 27 sounding programs of
/// `tools/lle_fx1_census.py` read 0.812471 to 0.812487.
const SYNTH_BUS_ROWS: (f32, f32) = (0.25, 3.25);

/// The two records of the SMP pair A and B buses (rows `0, 1` and `5, 6`).
///
/// VERIFIED: same boot log; bus 2.8497 (pair A) on `sharc-org`, `tools/fx1_bus_gains.py`.
const SMP_BUS_ROWS: (f32, f32) = (1.14, 2.5);

/// Share of SMP pair A in the FX1 master output (pair B: 0.2805).
///
/// VERIFIED: `tools/fx1_bus_gains.py`, both row states. Which piano layer each pair carries is not
/// traced (ASSUMED: pair A is layer A).
const SMP_PAIR_A_MIX: f32 = 0.7211;

/// FX1 gain from a synth voice to the master output at layer fader 1.0: `0.25 * 3.25 * 0.1866`
/// (0.1516; the earlier one-run reading 0.1513 is this product).
#[inline]
fn fx1_synth_gain() -> f32 {
    SYNTH_BUS_ROWS.0 * SYNTH_BUS_ROWS.1 * f32::from_bits(FX_MASTER_GAIN_WORD)
}

/// Amplitude ratio in dB.
#[inline]
fn db(ratio: f32) -> f32 {
    20.0 * ratio.log10()
}

/// Gain from the synth voice record to the DAC fraction at layer level `v / 127`: the layer fader,
/// [`fx1_synth_gain`] and the DAC doubling (`x` to `2 x`, VERIFIED in `fx_dac_fraction`).
#[inline]
fn lle_lane_to_dac_gain(level: f32) -> f32 {
    layer_gain(level, true) * fx1_synth_gain() * 2.0
}

/// DAC fraction per `y / 8192` unit and unit voice gain of the SMP ring on pair A: ring, bus rows,
/// pair weight, master word and DAC.
///
/// ASSUMED: the ring words enter FX1 unchanged (the transport reads unity) and the piano layer
/// fader is 1.0. At this scale a velocity 100 C4 stroke (ring peak 1.517,
/// `piano-receiver-scale.md` s2) passes the DAC clip, so one of these links is suspect.
#[inline]
fn piano_ring_to_dac_scale() -> f32 {
    SMP_RING_SAMPLE_SCALE
        * SMP_BUS_ROWS.0
        * SMP_BUS_ROWS.1
        * SMP_PAIR_A_MIX
        * f32::from_bits(FX_MASTER_GAIN_WORD)
        * 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::piano::downstream::fx_dac_fraction;
    /// Standard deviation of the census gaps in dB (same source, n = 159).
    const CENSUS_LANE_OVER_NATIVE_SD_DB: f32 = 10.2;

    /// Number of programs of the census.
    const CENSUS_N: f32 = 159.0;

    /// Gap in dB that the FX1 stage alone predicts between the voice record in DAC terms
    /// (`lane + 6.02 dB`, as the census reads it) and a native render at the DAC fraction.
    #[inline]
    fn fx1_predicted_census_gap_db() -> f32 {
        -db(fx1_synth_gain())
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
    fn fx1_synth_gain_is_the_bus_rows_times_the_master_word() {
        assert!((db(fx1_synth_gain()) + 16.39).abs() < 0.02);
        assert!((fx1_synth_gain() - 0.1516).abs() < 1e-4);
    }

    #[test]
    fn the_0_811_factor_is_the_synth_bus_row_product() {
        let r = SYNTH_BUS_ROWS.0 * SYNTH_BUS_ROWS.1;
        assert_eq!(r, 0.8125);
        assert!((db(r) + 1.80).abs() < 0.01);
    }

    #[test]
    fn lane_to_dac_is_minus_10_4_db_at_full_fader() {
        let g = lle_lane_to_dac_gain(1.0);
        assert!((db(g) + 10.36).abs() < 0.05, "{}", db(g));
        // the 2x of the DAC is the only part that is not in the FX1 gain
        assert!((db(g) - db(fx1_synth_gain()) - 6.02).abs() < 0.01);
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
    fn the_smp_path_is_8_9_db_over_the_native_default_and_past_the_dac_clip() {
        use crate::piano::downstream::{FX_DAC_CLIP_WORD, LEGACY_SAMPLE_SCALE};
        let s = piano_ring_to_dac_scale();
        assert!((s - 1.534).abs() < 2e-3, "{s}");
        let d = db(s / LEGACY_SAMPLE_SCALE);
        assert!((d - 8.91).abs() < 0.05, "{d}");
        // velocity 100 C4: ring peak 1.517 = 2 * 0.7585 of `y / 8192` times voice gain
        assert!(1.517 / SMP_RING_SAMPLE_SCALE * s > f32::from_bits(FX_DAC_CLIP_WORD));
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
