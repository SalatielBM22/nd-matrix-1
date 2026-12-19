//! Mod 1 RATE law per type (manual p.49): a rate in Hz for the LFO types, the carrier pitch for
//! Ring Mod.
//!
//! "Rate sets the pitch of the sine" (manual p.49): the RM carrier is audio rate and gives the
//! bell-like tones, so it cannot share the `0.1..20 Hz` LFO range of Tremolo / A-Pan. The spec
//! (`docs/specs/effects-and-routing.md` s2.1) names `20 Hz..2 kHz`.

use super::Mod1Type;

/// ASSUMED: LFO rate range of the panel knob in Hz (the plugin's `fx_selectors.rs` range; the
/// program load maps the 7 bit word onto `0.1..15.0` Hz, `LFO_LOAD_SPAN_HZ`). Confirm by measuring
/// the Rate knob end stops on hardware.
pub const MOD1_LFO_RATE_RANGE_HZ: (f32, f32) = (0.1, 20.0);
/// ASSUMED: Ring Mod carrier range in Hz, exponential in the knob position (pitch is perceived on
/// a log scale). The range is the engine spec's; the firmware RM word is not mapped to Hz.
pub const RING_MOD_CARRIER_RANGE_HZ: (f32, f32) = (20.0, 2000.0);
/// ASSUMED: Hz span of the program load for the LFO types (`0.1 + norm * 14.9`).
const LFO_LOAD_SPAN_HZ: f32 = 14.9;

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
        let (lo, hi) = RING_MOD_CARRIER_RANGE_HZ;
        lo * (hi / lo).powf(n)
    } else {
        0.1 + n * LFO_LOAD_SPAN_HZ
    }
}

/// Inverse of [`mod1_rate_hz_of_norm`], clamped to `0..=1`.
pub fn mod1_rate_norm_of_hz(ty: Mod1Type, hz: f32) -> f32 {
    let n = if ty == Mod1Type::RingMod {
        let (lo, hi) = RING_MOD_CARRIER_RANGE_HZ;
        (hz.max(lo) / lo).ln() / (hi / lo).ln()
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
    fn ring_mod_carrier_spans_20_hz_to_2_khz_and_lfo_types_keep_their_law() {
        assert_eq!(mod1_rate_hz_of_norm(Mod1Type::RingMod, 0.0), 20.0);
        assert!((mod1_rate_hz_of_norm(Mod1Type::RingMod, 1.0) - 2000.0).abs() < 0.01);
        assert!((mod1_rate_hz_of_norm(Mod1Type::RingMod, 0.5) - 200.0).abs() < 0.01);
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
