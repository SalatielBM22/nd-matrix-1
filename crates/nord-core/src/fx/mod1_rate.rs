//! Mod 1 RATE law per type (manual p.49): a rate in Hz for the LFO types, the carrier pitch for
//! Ring Mod.
//!
//! "Rate sets the pitch of the sine" (manual p.49): the RM carrier is audio rate and gives the
//! bell-like tones, so it cannot share the `0.1..20 Hz` LFO range of Tremolo / A-Pan. The shape
//! of the Ring Mod law is the firmware table `RM_RATE_128` (128 values, about 1144x from the first
//! to the last). The absolute Hz scale is measured for table values 1..=127 (carrier = word x F /
//! 2^32, [`RING_MOD_CARRIER_RANGE_HZ`], VERIFIED within 2 %, `RM_HZ_PER_WORD`); value 0 is still
//! open because the port's carrier stays stuck there (OQ82).

use super::fw_mod1_rest::rm_rate_word;
use super::Mod1Type;

/// ASSUMED: LFO rate range of the panel knob in Hz (the plugin's `fx_selectors.rs` range; the
/// program load maps the 7 bit word onto `0.1..15.0` Hz, `LFO_LOAD_SPAN_HZ`). Confirm by measuring
/// the Rate knob end stops on hardware.
pub const MOD1_LFO_RATE_RANGE_HZ: (f32, f32) = (0.1, 20.0);
/// Hz of one unit of the Ring Mod phase increment word: the phase is 32 bits per cycle and the
/// routine advances it once per DSP frame, so the carrier is `word * F / 2^32` with
/// `F = FIRMWARE_FRAME_RATE_HZ` (43,402.34 Hz).
///
/// VERIFIED within 2 %: measured on the oracle-exact port of the routine (`FwMod1Rest`, 500 of
/// 500 against the SHARC oracle). A DC input through the full-wet ring modulator crosses zero at
/// twice the carrier. The ratio measured / word law over `v = 1..=127` (22 values, step 6) runs
/// from +0.9 % (`v = 1`: 2.483 Hz against 2.460) through -0.7 % (`v = 31..67`) to a constant
/// -1.8 % from `v = 73` up (`v = 127`: 2616.5 Hz against 2663.8); the residual is not explained
/// (`docs/research/fx-ring-mod-carrier.md` s3). Test
/// `the_ring_mod_carrier_is_the_table_word_times_the_frame_rate_over_2_pow_32`. This resolves the
/// frames-per-call factor of OQ21 for the carrier: the routine runs on a block of two frames and
/// steps the phase per frame, so there is no halving. Value 0 is not covered: the port's carrier
/// stays stuck there (open).
const RM_HZ_PER_WORD: f64 = crate::organ::FIRMWARE_FRAME_RATE_HZ / 4_294_967_296.0;
/// Entries of the Ring Mod table.
const RM_STEPS: usize = 127;
/// Ring Mod carrier range in Hz: table entry 0 (`0x38400`, 2.33 Hz) to entry 127 (`0x0fb63b00`,
/// 2.66 kHz), 1144x. VERIFIED from entry 1 up (see `RM_HZ_PER_WORD`); entry 0 follows the same
/// word law.
pub const RING_MOD_CARRIER_RANGE_HZ: (f32, f32) = (
    (0x0003_8400_u32 as f64 * RM_HZ_PER_WORD) as f32,
    (0x0fb6_3b00_u32 as f64 * RM_HZ_PER_WORD) as f32,
);
/// ASSUMED: Hz span of the program load for the LFO types (`0.1 + norm * 14.9`).
const LFO_LOAD_SPAN_HZ: f32 = 14.9;

/// Carrier in Hz of the Ring Mod table entry `i`.
fn rm_hz(i: usize) -> f32 {
    (f64::from(rm_rate_word(i)) * RM_HZ_PER_WORD) as f32
}

/// Allowed rate range of `ty` in Hz.
pub fn mod1_rate_range(ty: Mod1Type) -> (f32, f32) {
    if ty == Mod1Type::RingMod {
        RING_MOD_CARRIER_RANGE_HZ
    } else {
        MOD1_LFO_RATE_RANGE_HZ
    }
}

/// Rate in Hz of the stored knob position `norm` (`0..=1`, the `.ns4p` rate field).
pub fn mod1_rate_hz_of_norm(ty: Mod1Type, norm: f32) -> f32 {
    let n = norm.clamp(0.0, 1.0);
    if ty == Mod1Type::RingMod {
        let x = n * RM_STEPS as f32;
        let i = (x.floor() as usize).min(RM_STEPS - 1);
        let f = x - i as f32;
        // The table is exponential, so interpolate on a log scale between two entries.
        rm_hz(i) * (rm_hz(i + 1) / rm_hz(i)).powf(f)
    } else {
        0.1 + n * LFO_LOAD_SPAN_HZ
    }
}

/// Inverse of [`mod1_rate_hz_of_norm`], clamped to `0..=1`.
pub fn mod1_rate_norm_of_hz(ty: Mod1Type, hz: f32) -> f32 {
    let n = if ty == Mod1Type::RingMod {
        let hz = hz.clamp(RING_MOD_CARRIER_RANGE_HZ.0, RING_MOD_CARRIER_RANGE_HZ.1);
        let mut i = 0;
        while i < RM_STEPS - 1 && rm_hz(i + 1) < hz {
            i += 1;
        }
        let f = (hz / rm_hz(i)).ln() / (rm_hz(i + 1) / rm_hz(i)).ln();
        (i as f32 + f) / RM_STEPS as f32
    } else {
        (hz - 0.1) / LFO_LOAD_SPAN_HZ
    };
    n.clamp(0.0, 1.0)
}

/// Rate to use after the type changed from `old` to `new`: the knob keeps its position along the
/// log scale of the old range, so Tremolo at 4 Hz becomes a mid-range carrier on RM and back.
pub fn mod1_rate_after_type_change(old: Mod1Type, new: Mod1Type, hz: f32) -> f32 {
    let (lo_o, hi_o) = mod1_rate_range(old);
    let (lo_n, hi_n) = mod1_rate_range(new);
    if (lo_o, hi_o) == (lo_n, hi_n) {
        return hz;
    }
    let pos = ((hz.clamp(lo_o, hi_o) / lo_o).ln() / (hi_o / lo_o).ln()).clamp(0.0, 1.0);
    lo_n * (hi_n / lo_n).powf(pos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_mod_carrier_follows_the_firmware_table_not_a_20_hz_to_2_khz_law() {
        let (lo, hi) = RING_MOD_CARRIER_RANGE_HZ;
        assert_eq!(mod1_rate_hz_of_norm(Mod1Type::RingMod, 0.0), lo);
        assert!((mod1_rate_hz_of_norm(Mod1Type::RingMod, 1.0) - hi).abs() < 0.5);
        assert!(
            (2.3..2.4).contains(&lo) && (2650.0..2670.0).contains(&hi),
            "{lo} {hi}"
        );
        assert!((hi / lo - 1144.0).abs() < 2.0, "{}", hi / lo);
        // Table entry 64 (the middle): 0x7a4100 / 0x38400 = 34.6x the lowest carrier.
        let mid = mod1_rate_hz_of_norm(Mod1Type::RingMod, 64.0 / 127.0);
        assert!(
            (mid / lo - 0x7a_4100 as f32 / 0x3_8400 as f32).abs() < 0.01,
            "{mid}"
        );
        assert_eq!(mod1_rate_hz_of_norm(Mod1Type::Tremolo, 0.0), 0.1);
        assert!((mod1_rate_hz_of_norm(Mod1Type::Tremolo, 1.0) - 15.0).abs() < 1e-5);
    }

    #[test]
    fn norm_and_hz_are_inverse_for_every_type() {
        for ty in [Mod1Type::RingMod, Mod1Type::Tremolo, Mod1Type::AutoPan] {
            for k in 0..=10 {
                let n = k as f32 / 10.0;
                let back = mod1_rate_norm_of_hz(ty, mod1_rate_hz_of_norm(ty, n));
                assert!((back - n).abs() < 1e-4, "{ty:?} {n} -> {back}");
            }
        }
    }

    #[test]
    fn changing_to_ring_mod_moves_a_tremolo_rate_into_the_carrier_range() {
        let rm = mod1_rate_after_type_change(Mod1Type::Tremolo, Mod1Type::RingMod, 4.0);
        let (lo, hi) = RING_MOD_CARRIER_RANGE_HZ;
        assert!(rm >= lo && rm <= hi && rm > 20.0, "{rm}");
        let back = mod1_rate_after_type_change(Mod1Type::RingMod, Mod1Type::Tremolo, rm);
        assert!((back - 4.0).abs() < 0.01, "{back}");
        assert_eq!(
            mod1_rate_after_type_change(Mod1Type::Tremolo, Mod1Type::Wah, 4.0),
            4.0
        );
        assert_eq!(mod1_rate_range(Mod1Type::AutoPan), MOD1_LFO_RATE_RANGE_HZ);
    }
}

#[cfg(test)]
mod carrier_tests {
    use super::super::fw_mod1_rest::{rm_rate_word, FwMod1Rest};
    use crate::organ::FIRMWARE_FRAME_RATE_HZ;

    /// Carrier of the verified RM port at table value `v`, in Hz: a DC input of 0.5 through the
    /// full-wet ring modulator is `0.5 * sine(carrier)`, so the output crosses zero twice per
    /// cycle.
    fn measured_carrier_hz(v: u32, seconds: f64) -> f64 {
        let fs = FIRMWARE_FRAME_RATE_HZ as f32;
        let mut rm = FwMod1Rest::new(4, v, 127, fs).unwrap();
        rm.set_exact_laws(true);
        rm.set_params(v, 127);
        let frames = (f64::from(fs) * seconds) as usize;
        let (mut prev, mut crossings) = (0.0f32, 0usize);
        for i in 0..frames {
            let y = rm.process_frame([0.5, 0.5])[0];
            if i > 400 && (prev < 0.0) != (y < 0.0) {
                crossings += 1;
            }
            prev = y;
        }
        crossings as f64 / 2.0 / seconds
    }

    #[test]
    fn the_ring_mod_carrier_is_the_table_word_times_the_frame_rate_over_2_pow_32() {
        for (v, seconds) in [
            (1u32, 60.0),
            (8, 40.0),
            (32, 12.0),
            (64, 4.0),
            (100, 2.0),
            (127, 2.0),
        ] {
            let want =
                f64::from(rm_rate_word(v as usize)) * FIRMWARE_FRAME_RATE_HZ / 4_294_967_296.0;
            let got = measured_carrier_hz(v, seconds);
            assert!(
                (got / want - 1.0).abs() < 0.025,
                "v={v}: measured {got} Hz, word law {want} Hz"
            );
        }
    }
}
