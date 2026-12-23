//! The delay feedback effect `FLAM` of the booted firmware (`kDlyFbFxType` 8 and 9), opt-in
//! through `FirmwareFx::delay_fb_flam` (`--fx-delay-fb-flam`).
//!
//! The delay unit installs a second stage after the delay, on the same buffer: `0x123A3E`, on a
//! synth unit (4 frames per call) and a piano unit (2 frames per call). The first channel of the
//! whole delay output (dry plus repeats) goes once through a 16-bit line and comes back late. The
//! second channel passes untouched. No feedback, no mix.
//!
//! VERIFIED: the delays and gains are the words of the booted firmware
//! (`tools/fx_delay_flam.py words`) and the structure matches the routine run alone on the live
//! oracle (`tools/fx_delay_flam.py compare`, `docs/research/fx-delay-flam.md`). ASSUMED on
//! hardware: that the dry note is late too, and that the first channel is the left one. The
//! firmware names the types 20 and 40 ms; the words give twice that.

use super::{DelayFeedbackFx, DelayUnit, LayerFxChain};
use crate::fx::fw_short_float::{fpack, funpack};

/// Delay of types 8 and 9 in frames of the unit that runs the stage: `2 (-c[-32] - 1)`.
/// VERIFIED: boot script (type 8) and ARM (type 9) words of a synth and a piano unit
/// (`tools/fx_delay_flam.py words`). The organ unit installs no such stage.
const fn unit_frames(unit: DelayUnit) -> [u32; 2] {
    match unit {
        DelayUnit::Synth => [3590, 7182],
        DelayUnit::Piano | DelayUnit::Organ => [1794, 3590],
    }
}

/// The line of one chain.
#[derive(Clone, Debug)]
struct Line {
    /// Short floats, as long as the longer delay.
    words: Vec<u16>,
    at: usize,
    /// Delay of each type in host frames.
    taps: [usize; 2],
}

impl Line {
    fn new(unit: DelayUnit, fs: f32) -> Self {
        let per_frame = f64::from(fs) / unit.frame_rate_hz();
        let taps = unit_frames(unit).map(|n| (f64::from(n) * per_frame).round().max(1.0) as usize);
        Self {
            words: vec![0; taps[1]],
            at: 0,
            taps,
        }
    }

    /// `x` goes in, the sample of one tap ago comes out.
    #[inline]
    fn process(&mut self, variation: bool, x: f32) -> f32 {
        let len = self.words.len();
        let mut from = self.at + len - self.taps[usize::from(variation)];
        if from >= len {
            from -= len;
        }
        let late = f32::from_bits(funpack(u32::from(self.words[from])));
        self.words[self.at] = fpack(x.to_bits()) as u16;
        self.at += 1;
        if self.at == len {
            self.at = 0;
        }
        late
    }
}

/// The stage of one chain.
#[derive(Clone, Debug, Default)]
pub(super) struct DelayFlam {
    line: Option<Box<Line>>,
    /// Whether the last frame ran through the stage.
    live: bool,
}

impl DelayFlam {
    /// Allocates the line ahead of the first frame.
    pub(super) fn reserve(&mut self, unit: DelayUnit, fs: f32) {
        if self.line.is_none() {
            self.line = Some(Box::new(Line::new(unit, fs)));
        }
    }

    /// The effect is off: the next start begins from an empty line.
    pub(super) fn park(&mut self) {
        self.live = false;
    }

    /// One frame of the delay output with its first channel late.
    #[inline]
    fn process(&mut self, unit: DelayUnit, variation: bool, fs: f32, frame: [f32; 2]) -> [f32; 2] {
        let live = std::mem::replace(&mut self.live, true);
        let line = self
            .line
            .get_or_insert_with(|| Box::new(Line::new(unit, fs)));
        if !live {
            line.words.fill(0);
        }
        [line.process(variation, frame[0]), frame[1]]
    }
}

impl LayerFxChain {
    /// Whether the delay feedback effect runs as the firmware tap on the delay output.
    pub(super) fn delay_flam_active(&self) -> bool {
        self.firmware_fx.delay_fb_flam && self.delay_fx == DelayFeedbackFx::Flam && !self.organ_unit
    }

    /// The stage after the delay: passes `frame` through unchanged unless `FLAM` is active.
    #[inline]
    pub(super) fn process_delay_flam(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.delay_flam_active() {
            self.delay_flam.park();
            return frame;
        }
        let (variation, fs) = (self.delay_fx_variation, self.sample_rate);
        self.delay_flam
            .process(self.delay_unit, variation, fs, frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 43_402.344;
    const UNIT_RATE: f32 = 86_804.69;

    fn stored(x: f32) -> f32 {
        f32::from_bits(funpack(fpack(x.to_bits())))
    }

    fn chain(on: bool, fx: DelayFeedbackFx, variation: bool) -> LayerFxChain {
        let mut c = LayerFxChain::new_native(FS);
        c.delay_enabled = true;
        c.delay_time_ms = 20.0;
        c.delay_feedback = 0.5;
        c.delay_mix = 0.5;
        c.delay_fx = fx;
        c.delay_fx_variation = variation;
        c.firmware_fx.delay_fb_flam = on;
        c
    }

    fn render(c: &mut LayerFxChain, n: usize) -> Vec<[f32; 2]> {
        (0..n)
            .map(|i| {
                let x = if i < 400 {
                    (i as f32 * 0.14).sin() * 0.5
                } else {
                    0.0
                };
                c.process_delay(x, x, 120.0, 1.0 / FS)
            })
            .collect()
    }

    #[test]
    fn the_first_channel_comes_back_after_the_tap_of_the_type() {
        for (fs, variation, at) in [
            (UNIT_RATE, false, 3590),
            (UNIT_RATE, true, 7182),
            (FS, false, 1795),
            (FS, true, 3591),
        ] {
            let mut f = DelayFlam::default();
            let out: Vec<[f32; 2]> = (0..7_300)
                .map(|i| {
                    let x = if i == 0 { [0.255, 0.3] } else { [0.0; 2] };
                    f.process(DelayUnit::Synth, variation, fs, x)
                })
                .collect();
            let heard: Vec<usize> = (0..out.len()).filter(|&i| out[i][0] != 0.0).collect();
            assert_eq!(heard, [at], "{fs} {variation}");
            assert_eq!(out[at][0], stored(0.255));
            assert_ne!(out[at][0], 0.255);
            assert_eq!(out[0][1], 0.3);
        }
    }

    #[test]
    fn each_unit_plays_the_tap_of_its_own_words() {
        for (unit, variation, at) in [
            (DelayUnit::Piano, false, 1794),
            (DelayUnit::Piano, true, 3590),
            (DelayUnit::Synth, false, 1795),
            (DelayUnit::Synth, true, 3591),
        ] {
            let mut c = chain(true, DelayFeedbackFx::Flam, variation);
            c.delay_unit = unit;
            c.reserve_firmware_stages();
            let first = (0..3_700)
                .map(|i| c.process_delay_flam([if i == 0 { 0.5 } else { 0.0 }; 2])[0])
                .position(|x| x != 0.0);
            assert_eq!(first, Some(at), "{unit:?} {variation}");
        }
    }

    #[test]
    fn a_type_change_moves_the_tap_on_the_same_line() {
        let mut f = DelayFlam::default();
        let unit = DelayUnit::Synth;
        f.process(unit, false, FS, [0.5, 0.0]);
        for _ in 1..3_591 {
            f.process(unit, false, FS, [0.0; 2]);
        }
        assert_eq!(f.process(unit, true, FS, [0.0; 2])[0], 0.5);
    }

    #[test]
    fn the_stage_delays_the_first_channel_of_the_whole_delay_output() {
        for variation in [false, true] {
            let out = render(&mut chain(true, DelayFeedbackFx::Flam, variation), 6_000);
            // The plain delay, then the same line on its output.
            let plain = render(&mut chain(false, DelayFeedbackFx::Off, variation), 6_000);
            let mut stage = DelayFlam::default();
            let want: Vec<[f32; 2]> = plain
                .iter()
                .map(|&f| stage.process(DelayUnit::Synth, variation, FS, f))
                .collect();
            assert_eq!(out, want);
            // The dry note: silent on the first channel until the tap, as it was on the second.
            assert_eq!(out[100], [0.0, plain[100][1]]);
            assert_ne!(plain[100][0], 0.0);
        }
    }

    #[test]
    fn other_effects_the_organ_unit_and_the_default_keep_the_engine_path() {
        for fx in [DelayFeedbackFx::Off, DelayFeedbackFx::Vibe] {
            let on = render(&mut chain(true, fx, false), 3_000);
            assert_eq!(on, render(&mut chain(false, fx, false), 3_000), "{fx:?}");
        }
        let organ = |on| {
            let mut c = chain(on, DelayFeedbackFx::Flam, false);
            c.organ_unit = true;
            render(&mut c, 3_000)
        };
        assert_eq!(organ(true), organ(false));
        let default = LayerFxChain::new_native(FS);
        assert!(!default.firmware_fx.delay_fb_flam);
    }

    #[test]
    fn a_reserved_and_restarted_stage_starts_empty() {
        let mut c = chain(true, DelayFeedbackFx::Flam, false);
        c.reserve_firmware_stages();
        assert!(c.delay_flam.line.is_some());
        render(&mut c, 500);
        c.delay_enabled = false;
        c.process_delay(0.0, 0.0, 120.0, 1.0 / FS);
        assert!(!c.delay_flam.live);
        let first: Vec<f32> = (0..1_800)
            .map(|_| c.delay_flam.process(c.delay_unit, false, FS, [0.0; 2])[0])
            .collect();
        assert!(first.iter().all(|&x| x == 0.0));
    }
}
