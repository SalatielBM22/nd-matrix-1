//! Piano level: the native sample scales against the firmware path from an SMP stroke to the DAC.
//!
//! Firmware side, three measured stages ([`docs/research/piano-bus-scale-end-to-end.md`]): the
//! SMP voice loop writes `bus += (y << 17) * gain >> 31` (bit-exact against the DSP image,
//! `smp_voice.rs`), the post stage turns a bus word into the ring float `bus * 2^-29` (unity,
//! `docs/research/piano-bus-convention.md` s2b), and the FX Core1 pass multiplies by
//! `DM(0xB651A) = 0.1866` and writes `fix(clip(2 x, 0.999)) * 2^31`
//! (`docs/research/piano-receiver-scale.md` s1). A stroke sample `y / 8192 = u` at unity gain
//! therefore reaches the DAC word as `4 G u = 0.7464 u` of `2^31`.
//!
//! The native engine unit is `scale * u` ([`sample_scale`], [`receiver_path_sample_scale`]); this
//! module measures each scale against the firmware DAC fraction of the same stroke sample.

use crate::piano::downstream::{
    bus_word_dac_fraction, receiver_path_sample_scale, sample_scale, FIRMWARE_SAMPLE_SCALE,
    LEGACY_SAMPLE_SCALE,
};
use crate::piano::smp_voice::mul_ssf;

/// DAC fraction of `2^31` the firmware produces for one stroke sample `y` (14-bit units) at the
/// voice gain `gain_q31`, through the three verified stages.
pub fn firmware_dac_fraction(y: i32, gain_q31: i32) -> f32 {
    let bus = mul_ssf(y << 17, gain_q31);
    bus_word_dac_fraction(bus)
}

/// Gap in dB of the native engine unit `scale * y / 8192 * gain` against the firmware DAC
/// fraction of the same sample (negative: the engine is quieter).
pub fn gap_db(scale: f32, y: i32, gain_q31: i32) -> f32 {
    let native = scale * (y as f32 / 8192.0) * (gain_q31 as f32 / 2_147_483_648.0);
    20.0 * (native / firmware_dac_fraction(y, gain_q31)).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Samples spanning the stroke range (`y = 8191` is full scale) at gains from 0.1 to unity.
    const CASES: [(i32, i32); 6] = [
        (8191, i32::MAX),
        (4096, 1 << 30),
        (2048, 1 << 29),
        (1000, 0x7000_0000),
        (500, 0x1000_0000),
        (-3000, 0x5000_0000),
    ];

    #[test]
    fn the_verified_chain_scale_is_the_firmware_dac_fraction_for_every_sample() {
        for (y, g) in CASES {
            let gap = gap_db(receiver_path_sample_scale(), y, g);
            assert!(gap.abs() < 0.01, "y={y} g={g:#x}: chain gap {gap} dB");
        }
    }

    /// MEASURED gaps: the legacy 0.55 sits 2.65 dB under the firmware path, the SMP bus convention
    /// 0.5 sits 3.48 dB under it. `--firmware-piano-bus` therefore moves the engine 0.83 dB
    /// further from the verified path, not closer (OQ20, D280).
    #[test]
    fn legacy_and_bus_scales_sit_below_the_firmware_path() {
        for (y, g) in CASES {
            let legacy = gap_db(LEGACY_SAMPLE_SCALE, y, g);
            let bus = gap_db(FIRMWARE_SAMPLE_SCALE, y, g);
            assert!((legacy + 2.65).abs() < 0.02, "y={y}: legacy {legacy} dB");
            assert!((bus + 3.48).abs() < 0.02, "y={y}: bus {bus} dB");
            assert!(
                bus.abs() > legacy.abs(),
                "the bus scale is farther from the firmware"
            );
        }
    }

    #[test]
    fn the_bus_scale_misses_the_one_decibel_flip_tolerance() {
        let g = i32::MAX;
        assert!(gap_db(FIRMWARE_SAMPLE_SCALE, 8191, g).abs() > 1.0);
        assert!(gap_db(sample_scale(true, false), 8191, g).abs() > 1.0);
    }
}
