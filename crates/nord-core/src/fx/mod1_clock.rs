//! Mod 1 under the Master Clock for A-PAN and TREM (opt-in `FirmwareFx::mod1_clock`).
//!
//! With `kFx1ClkEnable` = 1 the ARM handler of `kFx1RateClkDiv` rewrites the A-PAN (`0x122D93`)
//! and TREM (`0x122C39`) rows like the PUMP's (`fw_pump_clock`): the LFO position pointer
//! (`c[-0x1B]` A-PAN, `c[-0x1D]` TREM) points at the clock word (`0xC0C70` in FX core 1,
//! `0xB03F9` on the organ unit's PNO core 1) and the multiplier (`c[-0x1A]`, `c[-0x1C]`) is `N`,
//! the 15 steps of [`super::pump_sync_beats`].
//!
//! VERIFIED: ARM harness run, `N` of all 128 rate values on a synth, organ and piano unit
//! (`docs/research/fx-mod-types.md` s7.3); the ports with an external position match the
//! `sharc-fx` oracle vectors of `tests_mod1_clock_golden.rs` (`tools/fx_mod1_clock.py`).
//! ASSUMED: as for the PUMP, the word restarts at the sync switch (zero on the beat) unless
//! `pump_clock_law` supplies the never reset PNO word.

use super::fw_pump_clock::{multiplier, ClockWord};
use super::*;

/// Clock source of a Mod 1 stage.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct StageClock {
    /// Division period in engine frames and `N`; `None` is free run.
    sync: Option<(f64, u32)>,
    exact: bool,
    ext_word: u32,
    /// Position as a fraction of the span, so a tempo change keeps the phase.
    word: ClockWord,
}

impl StageClock {
    /// Sets the source and returns the multiplier word (1 in free run). A change between free run
    /// and the clock restarts the word at zero.
    pub(super) fn set(&mut self, clock: Option<(f64, f32)>, exact: bool, word: u32) -> u32 {
        if clock.is_some() != self.sync.is_some() {
            self.word.restart();
        }
        self.sync = clock.map(|(period, beats)| (period, multiplier(beats)));
        self.exact = exact;
        self.ext_word = word;
        self.sync.map_or(1, |s| s.1)
    }

    /// The position word of the next call of `frames` engine frames; `None` in free run.
    pub(super) fn next(&mut self, frames: u32) -> Option<u32> {
        let (period, n) = self.sync?;
        if self.exact {
            return Some(self.ext_word);
        }
        // the word wraps once per `n` divisions
        let span = period * f64::from(n);
        Some(self.word.advance(f64::from(frames), span))
    }
}

impl LayerFxChain {
    /// Stores the MST CLK division of a loaded program. `stored` is `Some(beats)` when its Mod 1
    /// is on with the flag set. The PUMP (10, 11) follows it at once; A-PAN and TREM (0..=3) keep
    /// it for `FirmwareFx::mod1_clock`, set before or after the load.
    pub(crate) fn load_mod1_clock(&mut self, ty: u8, stored: Option<f32>) {
        self.mod1_sync_beats = stored.filter(|_| matches!(ty, 10 | 11));
        self.mod1_program_beats = stored.filter(|_| ty <= 3);
        self.apply_mod1_clock();
    }

    /// Switches the stored A-PAN / TREM division on under `FirmwareFx::mod1_clock`.
    pub(crate) fn apply_mod1_clock(&mut self) {
        if self.firmware_fx.mod1_clock {
            self.mod1_sync_beats = self.mod1_sync_beats.or(self.mod1_program_beats);
        }
    }

    /// Whether the firmware stage of `kFx1Type` `ty` reads the Master Clock when synced.
    pub(super) fn mod1_stage_takes_clock(&self, ty: u8) -> bool {
        matches!(ty, 10 | 11) || (ty <= 3 && self.firmware_fx.mod1_clock)
    }
}

#[cfg(test)]
mod tests {
    use super::super::fw_allpass::FwAllpass;
    use super::super::fw_autopan::FwAutoPan;
    use super::super::fw_words::assert_close;
    use super::super::tests_mod1_clock_golden as g;
    use super::*;

    /// Relative tolerance of the two f32 ports against the 40-bit oracle.
    const TOLERANCE: f32 = 5.0e-6;

    #[test]
    fn the_auto_pan_with_an_external_position_matches_the_oracle() {
        let ctx: [u32; 32] = std::array::from_fn(|k| g::PAN_CTX[k]);
        let mut pan = FwAutoPan::from_words(ctx);
        for (call, word) in g::CLOCK_WORDS.into_iter().enumerate() {
            let mut frames: [f32; 8] =
                std::array::from_fn(|k| f32::from_bits(g::PAN_IN[8 * call + k]));
            pan.process_at(Some(word), &mut frames);
            let want = &g::PAN_OUT[8 * call..8 * call + 8];
            assert_close(
                &frames.map(f32::to_bits),
                want,
                TOLERANCE,
                &format!("call {call}"),
            );
        }
    }

    #[test]
    fn the_tremolo_with_an_external_position_matches_the_oracle() {
        let ctx: [u32; 37] = std::array::from_fn(|k| g::TREM_CTX[k]);
        let mut trem = FwAllpass::from_words(ctx);
        for (call, word) in g::CLOCK_WORDS.into_iter().enumerate() {
            let mut frames: [f32; 8] =
                std::array::from_fn(|k| f32::from_bits(g::TREM_IN[8 * call + k]));
            trem.process([word, !word], &mut frames);
            let want = &g::TREM_OUT[8 * call..8 * call + 8];
            assert_close(
                &frames.map(f32::to_bits),
                want,
                TOLERANCE,
                &format!("call {call}"),
            );
        }
    }

    #[test]
    fn the_stage_clock_wraps_once_per_n_divisions_and_restarts_on_the_switch() {
        let mut c = StageClock::default();
        assert_eq!(c.next(4), None);
        assert_eq!(c.set(Some((1_000.0, 16.0)), false, 0), 2);
        assert_eq!(c.next(4), Some(0));
        let mut wraps = 0;
        let mut last = 0;
        for _ in 0..(3 * 2_000 / 4) {
            let w = c.next(4).unwrap();
            wraps += u32::from(w < last);
            last = w;
        }
        assert_eq!(wraps, 3, "three spans of N = 2 divisions");
        assert_eq!(c.set(None, false, 0), 1);
        c.set(Some((1_000.0, 16.0)), false, 0);
        assert_eq!(c.next(4), Some(0), "restarts");
        c.set(Some((1_000.0, 16.0)), true, 0x1234);
        assert_eq!(c.next(4), Some(0x1234), "the exact word is read as is");
    }

    #[test]
    fn a_tempo_change_keeps_the_phase() {
        let mut c = StageClock::default();
        c.set(Some((24_000.0, 1.0)), false, 0);
        for _ in 0..96_000 {
            c.next(4);
        }
        let before = c.next(4).unwrap();
        c.set(Some((24_000.0 * 120.0 / 140.0, 1.0)), false, 0);
        let after = c.next(4).unwrap();
        // one call further on, not a jump to the new tempo's position
        let step = after.wrapping_sub(before);
        assert!(step < 30_000, "{before:#x} then {after:#x}");
    }

    /// Ducks per second of a full depth tremolo at 120 BPM.
    fn tremolo_hz(fx: &mut LayerFxChain) -> f64 {
        let g: Vec<f32> = (0..48_000 * 6)
            .map(|_| fx.process_frame_with_bpm([0.5, 0.5], 120.0)[0])
            .collect();
        let y = &g[48_000..];
        let ups = y.windows(2).filter(|w| w[0] < 0.25 && w[1] >= 0.25).count();
        ups as f64 / (y.len() as f64 / 48_000.0)
    }

    fn chain(on: bool) -> LayerFxChain {
        let mut fx = LayerFxChain::new(48_000.0);
        fx.reverb_model = ReverbModel::Off;
        fx.firmware_fx = FirmwareFx {
            mod1: true,
            mod1_clock: on,
            ..FirmwareFx::OFF
        };
        fx.mod1_type = Mod1Type::Tremolo;
        fx.mod1_type_raw = Some(2);
        fx.mod1_rate_raw = Some(73);
        fx.mod1_amount = 1.0;
        fx
    }

    #[test]
    fn a_synced_tremolo_follows_the_tempo_only_under_the_switch() {
        // rate 73 is N = 32: one cycle per beat, 2 Hz at 120 BPM (free run at 73: 3.0 Hz)
        let mut on = chain(true);
        on.load_mod1_clock(2, Some(1.0));
        assert_eq!(on.mod1_sync_beats, Some(1.0));
        let hz = tremolo_hz(&mut on);
        assert!((hz - 2.0).abs() < 0.25, "{hz}");

        let mut off = chain(false);
        off.load_mod1_clock(2, Some(1.0));
        assert_eq!(
            off.mod1_sync_beats, None,
            "the default ignores the stored flag"
        );
        assert_eq!(off.mod1_program_beats, Some(1.0));
        let free = tremolo_hz(&mut off);
        assert!((free - 3.0).abs() < 0.25, "{free}");

        // the switch after the load
        off.firmware_fx.mod1_clock = true;
        off.apply_mod1_clock();
        assert_eq!(off.mod1_sync_beats, Some(1.0));
    }
}
