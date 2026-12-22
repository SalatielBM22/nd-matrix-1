//! Reverb VARIATION of the left-hand types (manual OS v1.6x p.52-53): SPRING gets a longer tail,
//! BOOTH and ROOM a longer pre-delay. (STAGE, HALL and CATHEDRAL have CHORALE instead, see
//! `ReverbColor::Chorale`.)
//!
//! These are the engine FDN fallback: the default (`FirmwareFx::reverb`) runs the ported firmware routines,
//! which take the variation as part of the type. Every number here is `ASSUMED`; with
//! `LayerFxChain::reverb_variation == false` (the default) none of this touches the signal, so
//! renders stay bit-identical to the engine without the feature.

use super::*;

/// Pre-delay line length per channel: 8192 samples (about 170 ms at 48 kHz, 85 ms at 96 kHz).
/// Note: clamps `FW_ROOM_PREDELAY_SEC` (137.9 ms) above ~59.4 kHz (96 kHz would need 13,236).
pub(super) const PREDELAY_LEN: usize = 8192;

/// ASSUMED: SPRING VARIATION raises the feedback gain from 0.77 to 0.86, about 1.7 times the decay
/// time (`ln(1/0.77) / ln(1/0.86)`); the manual only says "longer". Confirm with a decay measurement
/// of Spring with and without VARIATION on a Stage 4.
pub(super) const SPRING_VARIATION_DECAY: f32 = 0.86;

/// ASSUMED: BOOTH / ROOM VARIATION pre-delay of 35 ms ("longer pre-delay", the normal types have
/// none); confirm by recording the onset of the reverb tail after an impulse.
pub(super) const PREDELAY_VARIATION_SEC: f32 = 0.035;

/// VERIFIED (`fw_rvbm_words.rs` `0x9438d`: BoothPre 1324 - Booth 262 = 1062 calls at
/// `FIRMWARE_FRAME_RATE_HZ / 4` = 10,850.586 Hz; confirmed by `reverb_lle_compare` on
/// `FwReverbMulti` oracle: first echo 81.0 -> 169.6 ms, +88.6 ms at 48 kHz = +97.99 ms at
/// 43,402.34 Hz): Booth VARIATION added pre-delay (97.875 ms).
pub(super) const FW_BOOTH_PREDELAY_SEC: f32 =
    1062.0 / (crate::organ::FIRMWARE_FRAME_RATE_HZ as f32 / 4.0);

/// VERIFIED (`fw_rvbm_words.rs` `0x9438d`: RoomPre 1766 - Room 270 = 1496 calls at
/// `FIRMWARE_FRAME_RATE_HZ / 4` = 10,850.586 Hz; confirmed by `reverb_lle_compare` on
/// `FwReverbMulti` oracle: first echo 102.2 -> 226.9 ms, +124.7 ms at 48 kHz = +137.91 ms at
/// 43,402.34 Hz): Room VARIATION added pre-delay (137.873 ms).
pub(super) const FW_ROOM_PREDELAY_SEC: f32 =
    1496.0 / (crate::organ::FIRMWARE_FRAME_RATE_HZ as f32 / 4.0);

/// Pre-delay ring buffer of the reverb input (preallocated, no allocation while rendering).
#[derive(Debug, Clone)]
pub(super) struct RevPredelay {
    buf: Box<[[f32; PREDELAY_LEN]; 2]>,
    idx: usize,
}

impl RevPredelay {
    pub(super) fn new() -> Self {
        Self {
            buf: crate::heap_array::zeroed_rows::<2, PREDELAY_LEN>(),
            idx: 0,
        }
    }

    /// Writes `(l, r)` and returns the pair written `delay` samples ago (`delay` is clamped).
    pub(super) fn process(&mut self, l: f32, r: f32, delay: usize) -> [f32; 2] {
        let delay = delay.clamp(1, PREDELAY_LEN - 1);
        self.buf[0][self.idx] = l;
        self.buf[1][self.idx] = r;
        let read = (self.idx + PREDELAY_LEN - delay) % PREDELAY_LEN;
        self.idx = (self.idx + 1) % PREDELAY_LEN;
        [self.buf[0][read], self.buf[1][read]]
    }
}

impl LayerFxChain {
    /// Feedback gain of the reverb type, with the SPRING VARIATION applied.
    pub(super) fn reverb_decay(&self, base: f32) -> f32 {
        if self.reverb_variation && self.reverb_model == ReverbModel::Spring {
            SPRING_VARIATION_DECAY
        } else {
            base
        }
    }

    /// Reverb input after the pre-delay of BOOTH / ROOM VARIATION (the dry path stays undelayed).
    pub(super) fn reverb_input(&mut self, l: f32, r: f32) -> [f32; 2] {
        let predelay_sec = if self.fw_reverb_predelay {
            match self.reverb_model {
                ReverbModel::Booth => FW_BOOTH_PREDELAY_SEC,
                ReverbModel::Room => FW_ROOM_PREDELAY_SEC,
                _ => PREDELAY_VARIATION_SEC,
            }
        } else {
            PREDELAY_VARIATION_SEC
        };
        let delayed =
            self.rev_predelay
                .process(l, r, (predelay_sec * self.sample_rate).round() as usize);
        let wants = self.reverb_variation
            && matches!(self.reverb_model, ReverbModel::Booth | ReverbModel::Room);
        if wants {
            delayed
        } else {
            [l, r]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn impulse_response(fx: &mut LayerFxChain, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|i| {
                let x = if i == 0 { 1.0 } else { 0.0 };
                fx.process_reverb(x, x, 1.0 / 48_000.0)
            })
            .collect()
    }

    fn reverb(model: ReverbModel, variation: bool) -> LayerFxChain {
        let mut fx = LayerFxChain::new(48_000.0);
        // These tests pin the engine FDN (`--legacy-reverb`); the default is the firmware routine.
        fx.firmware_fx.reverb = false;
        fx.firmware_fx.reverb_mix = false;
        fx.reverb_model = model;
        fx.reverb_mix = 0.5;
        fx.reverb_variation = variation;
        fx
    }

    /// First sample index where the wet tail (dry part removed) exceeds `thr`.
    fn onset(ir: &[[f32; 2]], thr: f32) -> usize {
        ir.iter()
            .enumerate()
            .skip(1)
            .find(|(_, s)| s[0].abs() > thr)
            .map_or(usize::MAX, |(i, _)| i)
    }

    #[test]
    fn variation_off_is_repeatable() {
        for model in [
            ReverbModel::Booth,
            ReverbModel::Room,
            ReverbModel::Spring,
            ReverbModel::Stage,
        ] {
            let a = impulse_response(&mut reverb(model, false), 6000);
            let b = impulse_response(&mut reverb(model, false), 6000);
            assert_eq!(a, b);
        }
    }

    #[test]
    fn stage_hall_cathedral_variation_is_chorale_and_combines_with_bright_and_dark() {
        for model in [
            ReverbModel::Stage,
            ReverbModel::Hall,
            ReverbModel::Cathedral,
        ] {
            let mut plain = reverb(model, false);
            let mut chorale = reverb(model, true);
            assert!(!plain.reverb_chorale() && chorale.reverb_chorale());
            assert_ne!(
                impulse_response(&mut plain, 6000),
                impulse_response(&mut chorale, 6000),
                "the variation modulates the tail"
            );
            // BRIGHT and DARK keep working on top of CHORALE (manual p.52-53).
            let rend = |color: ReverbColor| {
                let mut r = reverb(model, true);
                r.firmware_fx.reverb = false; // the engine model: damping per colour
                r.reverb_color = color;
                impulse_response(&mut r, 48_000) // past the first feedback pass
            };
            assert!(chorale.reverb_chorale());
            assert_ne!(rend(ReverbColor::Bright), rend(ReverbColor::Dark));
            assert_ne!(rend(ReverbColor::Normal), rend(ReverbColor::Bright));
            let mut dark = reverb(model, true);
            dark.reverb_color = ReverbColor::Dark;
            assert!(dark.reverb_chorale(), "colour does not switch CHORALE off");
        }
        let mut spring = reverb(ReverbModel::Spring, true);
        assert!(!spring.reverb_chorale());
        spring.reverb_color = ReverbColor::Chorale;
        assert!(spring.reverb_chorale(), "legacy Chorale colour still works");
    }

    #[test]
    fn booth_and_room_variation_delay_the_tail_by_the_predelay() {
        for model in [ReverbModel::Booth, ReverbModel::Room] {
            let plain = impulse_response(&mut reverb(model, false), 8000);
            let var = impulse_response(&mut reverb(model, true), 8000);
            let (p, v) = (onset(&plain, 1e-3), onset(&var, 1e-3));
            let pre = (PREDELAY_VARIATION_SEC * 48_000.0).round() as usize;
            assert!(
                v >= p + pre - 4 && v <= p + pre + 4,
                "{model:?}: onset {p} -> {v}, pre-delay {pre}"
            );
        }
    }

    #[test]
    fn spring_variation_lengthens_the_tail_and_adds_no_predelay() {
        let plain = impulse_response(&mut reverb(ReverbModel::Spring, false), 48_000);
        let var = impulse_response(&mut reverb(ReverbModel::Spring, true), 48_000);
        let tail = |ir: &[[f32; 2]]| ir[30_000..].iter().map(|s| s[0].abs()).fold(0.0, f32::max);
        assert!(tail(&var) > 2.0 * tail(&plain), "longer decay");
        assert_eq!(onset(&plain, 1e-3), onset(&var, 1e-3), "no pre-delay");
        assert!(var.iter().all(|s| s[0].is_finite() && s[1].is_finite()));
    }

    fn rvbm_predelay_word(rvb_type: usize) -> u32 {
        let idx = super::fw_rvbm_words::TYPES
            .iter()
            .position(|&t| t == rvb_type)
            .expect("rvb_type present in fw_rvbm_words");
        super::fw_rvbm_words::TYPE_WORDS[idx]
            .iter()
            .find(|&&(addr, _)| addr == 0x9438d)
            .map(|&(_, word)| word)
            .expect("0x9438d present in type block")
    }

    #[test]
    fn fw_reverb_predelay_matches_booth_and_room_firmware_deltas() {
        let call_rate = crate::organ::FIRMWARE_FRAME_RATE_HZ as f32 / 4.0;
        for (model, base_type, var_type) in [
            (ReverbModel::Booth, 2usize, 3usize),
            (ReverbModel::Room, 4usize, 5usize),
        ] {
            let delta_calls = rvbm_predelay_word(var_type) - rvbm_predelay_word(base_type);
            let expect_sec = delta_calls as f32 / call_rate;
            let plain = impulse_response(&mut reverb(model, false), 10_000);
            let mut opt = reverb(model, true);
            opt.fw_reverb_predelay = true;
            let var = impulse_response(&mut opt, 10_000);
            let (p, v) = (onset(&plain, 1e-3), onset(&var, 1e-3));
            let pre = (expect_sec * 48_000.0).round() as usize;
            assert!(
                v >= p + pre - 4 && v <= p + pre + 4,
                "{model:?}: onset {p} -> {v}, expected pre-delay {pre} (delta {delta_calls} calls)"
            );
        }
    }

    #[test]
    fn predelay_line_returns_the_input_after_the_delay_and_clamps() {
        let mut p = RevPredelay::new();
        let out: Vec<f32> = (0..8)
            .map(|i| p.process(if i == 0 { 1.0 } else { 0.0 }, 0.0, 3)[0])
            .collect();
        assert_eq!(out, [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
        // A zero or oversized delay never reads outside the line.
        p.process(0.5, 0.5, 0);
        p.process(0.5, 0.5, usize::MAX);
    }
}
