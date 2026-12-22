//! Opt-in firmware percussion envelope and levels (`--b3-percussion-envelope on`).
//!
//! Research: `docs/research/organ-percussion-consumer.md`, D465. The B3 processor `0x121E2B` keeps
//! the percussion envelope `e` in `DM 0xB44B4` and steps it once per DSP frame:
//! `e = clip(a e + b, -1, 1)`, with `(a, b) = (B44B6, B44BA)` while the gate `DM 0xB44C2` is
//! positive (no key held) and `(B44B8, B44BC)` while it is 0 (keys held). The percussion partial is
//! scaled by `max(e, 0)^2 * B44BE` (and by 1.447 when `B44EB = 1`). Poly percussion keeps the
//! legacy envelope: what the firmware does for it is not measured.

use super::lane_mix::FIRMWARE_FRAME_RATE_HZ;
use super::{OrganLayer, OrganModel};

/// VERIFIED: IEEE bits of `(a, b)` for no key held (`DM 0xB44B6`, `0xB44BA`), of a held key slow
/// and fast (`B44B8`, `B44BC`); the ARM words of `b3_perc_fw::perc_block`, roles checked by
/// `organ::b3_bass_fw::perc_env_oracle` (the law reproduces `DM 0xB44B4` over 50,000 frames within 6e-4, firmware float rounding).
pub(super) const CHARGE: (u32, u32) = (0x3F7F_C654, 0x3A69_4800);
/// VERIFIED: see [`CHARGE`].
pub(super) const DECAY_SLOW: (u32, u32) = (0x3F7F_FF58, 0xB7C0_0000);
/// VERIFIED: see [`CHARGE`].
pub(super) const DECAY_FAST: (u32, u32) = (0x3F7F_FC10, 0xB866_8000);
/// VERIFIED: `DM 0xB44BE` words of normal/soft x slow/fast (`b3_perc_fw::perc_block`).
const LEVEL_NORMAL: u32 = 0x3EB2_3278;
/// VERIFIED: see [`LEVEL_NORMAL`].
const LEVEL_FAST: u32 = 0x3F01_3162;
/// VERIFIED: see [`LEVEL_NORMAL`].
const LEVEL_SOFT: u32 = 0x3DA4_52F0;
/// VERIFIED: see [`LEVEL_NORMAL`].
const LEVEL_FAST_SOFT: u32 = 0x3DEE_4510;
/// VERIFIED: the processor output with `DM 0xB44EB = 1` (soft) over `0`, flat over five pitches
/// (1.447 to 1.460), `perc_env_oracle::b44eb_is_a_flat_gain_of_1_447`.
pub(super) const SOFT_WORD_GAIN: f32 = 1.4473;

/// One step of the affine envelope over `n` DSP frames, clipped to `[-1, 1]`.
///
/// Each host sample advances `n = 43402.34 / rate` frames: the closed form of the affine map, so
/// the curve does not depend on the host rate.
#[derive(Debug, Clone, Copy)]
struct Map {
    a: f64,
    target: f64,
}

impl Map {
    fn new((a, b): (u32, u32), frames: f64) -> Self {
        let (a, b) = (f64::from(f32::from_bits(a)), f64::from(f32::from_bits(b)));
        Self {
            a: a.powf(frames),
            target: b / (1.0 - a),
        }
    }

    fn step(self, e: f64) -> f64 {
        (self.target + (e - self.target) * self.a).clamp(-1.0, 1.0)
    }
}

/// Envelope state of one layer (fixed size; the powers are computed at construction).
#[derive(Debug, Clone)]
pub(super) struct FwPercEnv {
    on: bool,
    e: f64,
    charge: Map,
    slow: Map,
    fast: Map,
}

impl FwPercEnv {
    pub(super) fn new(sample_rate: f32) -> Self {
        let frames = FIRMWARE_FRAME_RATE_HZ / f64::from(sample_rate);
        Self {
            on: false,
            // ASSUMED: charged at start (the LLE boot holds the gate `B44C2 = 1.0`).
            e: 1.0,
            charge: Map::new(CHARGE, frames),
            slow: Map::new(DECAY_SLOW, frames),
            fast: Map::new(DECAY_FAST, frames),
        }
    }

    /// Advances one host sample and returns the gain `max(e, 0)^2`.
    fn advance(&mut self, keys_held: bool, fast: bool) -> f32 {
        let map = match (keys_held, fast) {
            (false, _) => self.charge,
            (true, false) => self.slow,
            (true, true) => self.fast,
        };
        self.e = map.step(self.e);
        self.gain()
    }

    pub(super) fn gain(&self) -> f32 {
        let e = self.e.max(0.0) as f32;
        e * e
    }
}

impl OrganLayer {
    /// Switches the firmware percussion envelope and levels (`--b3-percussion-envelope on`);
    /// default off.
    pub fn set_percussion_fw_env(&mut self, on: bool) {
        self.percussion_fw_env.on = on;
    }

    /// Whether the firmware percussion envelope is requested.
    pub fn percussion_fw_env_on(&self) -> bool {
        self.percussion_fw_env.on
    }

    /// Requested and applicable: a B3 layer with single-trigger percussion.
    pub(super) fn percussion_fw_env_active(&self) -> bool {
        self.percussion_fw_env.on && self.model == OrganModel::B3 && !self.percussion_poly
    }

    /// Advances the firmware envelope by one host sample (also on idle frames: it recharges).
    pub(super) fn advance_percussion_fw_env(&mut self) {
        if !self.percussion_fw_env_active() {
            return;
        }
        let gain = self
            .percussion_fw_env
            .advance(self.active_key_count != 0, self.percussion_fast_decay);
        self.percussion_env = if self.percussion_enabled { gain } else { 0.0 };
    }

    /// Percussion gain over the 8' bus scale: the legacy `0.12` / `0.06`, or with the opt-in the
    /// firmware level words over the normal slow one. ASSUMED: the absolute anchor (normal slow
    /// stays `0.12`, the firmware bus units are not mapped to the native bus).
    pub(super) fn percussion_level(&self) -> f32 {
        if !self.percussion_fw_env_active() {
            return if self.percussion_soft { 0.06 } else { 0.12 };
        }
        0.12 * self.percussion_level_ratio()
    }

    /// Firmware level of the speed and level settings over normal slow: the `0xB44BE` words and
    /// the `0xB44EB` boost of Soft.
    pub(super) fn percussion_level_ratio(&self) -> f32 {
        let (word, eb) = match (self.percussion_fast_decay, self.percussion_soft) {
            (false, false) => (LEVEL_NORMAL, 1.0),
            (true, false) => (LEVEL_FAST, 1.0),
            (false, true) => (LEVEL_SOFT, SOFT_WORD_GAIN),
            (true, true) => (LEVEL_FAST_SOFT, SOFT_WORD_GAIN),
        };
        eb * (f32::from_bits(word) / f32::from_bits(LEVEL_NORMAL))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::types::NUM_TONEWHEELS;

    const FS: f32 = 48_000.0;

    fn layer(fast: bool) -> OrganLayer {
        let mut o = OrganLayer::new(FS);
        o.percussion_enabled = true;
        o.percussion_fast_decay = fast;
        o.percussion_soft = false;
        o.set_percussion_fw_env(true);
        o
    }

    fn run(o: &mut OrganLayer, seconds: f32) {
        for _ in 0..(seconds * FS) as usize {
            o.render_frame();
        }
    }

    #[test]
    fn a_held_note_follows_the_squared_linear_exponential_law() {
        // VERIFIED law: half gain at 0.215 s (slow) and silence after 0.835 s / 0.283 s
        for (fast, half, silent) in [(false, 0.215, 0.84), (true, 0.064, 0.29)] {
            let mut o = layer(fast);
            o.note_on(60);
            run(&mut o, half);
            assert!(
                (o.percussion_env - 0.5).abs() < 0.01,
                "{}",
                o.percussion_env
            );
            run(&mut o, silent - half);
            assert_eq!(o.percussion_env, 0.0);
        }
    }

    #[test]
    fn the_envelope_recharges_only_while_no_key_is_held() {
        let mut o = layer(true);
        o.note_on(60);
        run(&mut o, 0.5);
        o.note_on(64); // legato: no retrigger
        run(&mut o, 0.01);
        assert_eq!(o.percussion_env, 0.0);
        o.note_off(60);
        o.note_off(64);
        run(&mut o, 0.005); // 5 ms of charge is not full
        o.note_on(60);
        run(&mut o, 0.001);
        assert!(o.percussion_env < 0.5, "{}", o.percussion_env);
        o.note_off(60);
        run(&mut o, 0.3);
        o.note_on(60);
        run(&mut o, 1.0 / FS);
        assert!(o.percussion_env > 0.99, "{}", o.percussion_env);
    }

    /// Percussion partial of one key at a full envelope, 8' drawbar silent.
    fn partial(fw: bool, fast: bool, soft: bool) -> f32 {
        let mut o = OrganLayer::new(FS);
        o.legacy_b3 = true;
        o.percussion_enabled = true;
        o.percussion_fast_decay = fast;
        o.percussion_soft = soft;
        o.drawbars = [0; 9];
        o.set_percussion_fw_env(fw);
        o.note_on(69);
        o.percussion_env = 1.0;
        let mut buses = [[0.0f32; NUM_TONEWHEELS]; 2];
        buses[0][57] = 1.0;
        o.sum_drawbars(&buses, 1)[0]
    }

    #[test]
    fn the_levels_are_the_firmware_ratios_and_the_default_keeps_the_legacy_ones() {
        let base = partial(true, false, false);
        assert!((base - partial(false, false, false)).abs() < 1e-7, "anchor");
        for ((fast, soft), want) in [
            ((true, false), 1.45),
            ((false, true), 0.3337),
            ((true, true), 0.4838),
        ] {
            let got = partial(true, fast, soft) / base;
            assert!((got - want).abs() < 2e-4, "{fast} {soft} {got}");
        }
        assert!((partial(false, false, true) / base - 0.5).abs() < 1e-6);
        assert!((partial(false, true, false) / base - 1.0).abs() < 1e-6);
    }

    #[test]
    fn off_by_default_and_poly_and_other_models_keep_the_legacy_envelope() {
        let mut o = OrganLayer::new(FS);
        assert!(!o.percussion_fw_env_on());
        o.set_percussion_fw_env(true);
        assert!(o.percussion_fw_env_on());
        o.percussion_poly = true;
        assert!(!o.percussion_fw_env_active());
        o.percussion_poly = false;
        o.model = OrganModel::Vox;
        assert!(!o.percussion_fw_env_active());
    }
}
