//! The delay feedback effect `SPACE` of the booted firmware (`kDlyFbFxType` 10 and 11), opt-in
//! through `FirmwareFx::delay_fb_space` (`--fx-delay-fb-space`).
//!
//! The delay unit installs a second stage after the delay, on the same buffer: `0x123C0F` on a
//! synth unit (4 frames per call) and `0x123ABE` on a piano unit (2 frames per call, the same
//! times). Per channel it is four Schroeder all-passes in series on one 16-bit delay line, and a
//! fixed mix. It processes the whole delay output once, outside the feedback loop: dry plus
//! repeats. Feedback and delay mix change none of its words.
//!
//! VERIFIED: the constants are the words the ARM writes (`tools/fx_delay_space.py words`) and the
//! structure matches the routine run alone on the live oracle (`tools/fx_delay_space.py compare`,
//! `docs/research/fx-delay-space.md`). ASSUMED on hardware: that the dry note is diffused too.

use super::{DelayFeedbackFx, LayerFxChain};
use crate::fx::fw_short_float::{fpack, funpack};

/// Frame rate of a synth unit, the rate `DELAYS` counts in.
const UNIT_RATE: f32 = 86_804.69;
/// All-pass delays per channel in synth unit frames. VERIFIED: twice the differences of the read
/// offsets `c[-32 .. -25]` the ARM writes; a piano unit writes half of them.
const DELAYS: [[u32; 4]; 2] = [[456, 1112, 880, 688], [488, 1152, 856, 640]];
/// All-pass gain, `c[-13]` (`c[-14]` is its negative). VERIFIED.
const G: f32 = 0.7;
/// `(wet, dry)` of the two types, `c[-16]` and `c[-18]`. VERIFIED.
const MIX: [(f32, f32); 2] = [(0.707, 0.707), (1.0, 0.0)];

/// One all-pass on a packed line.
#[derive(Clone, Debug)]
struct AllPass {
    line: Vec<u16>,
    at: usize,
}

impl AllPass {
    fn new(frames: u32, fs: f32) -> Self {
        let len = (frames as f32 * fs / UNIT_RATE).round().max(1.0) as usize;
        Self {
            line: vec![0; len],
            at: 0,
        }
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let delayed = f32::from_bits(funpack(u32::from(self.line[self.at])));
        let y = delayed + G * x;
        self.line[self.at] = fpack((x - G * y).to_bits()) as u16;
        self.at += 1;
        if self.at == self.line.len() {
            self.at = 0;
        }
        y
    }
}

/// The lines of both channels.
#[derive(Clone, Debug)]
struct Diffuser([[AllPass; 4]; 2]);

impl Diffuser {
    fn new(fs: f32) -> Self {
        Self(DELAYS.map(|channel| channel.map(|frames| AllPass::new(frames, fs))))
    }

    fn clear(&mut self) {
        for stage in self.0.iter_mut().flatten() {
            stage.line.fill(0);
        }
    }

    #[inline]
    fn process(&mut self, variation: bool, frame: [f32; 2]) -> [f32; 2] {
        let (wet, dry) = MIX[usize::from(variation)];
        std::array::from_fn(|ch| {
            let diffused = self.0[ch].iter_mut().fold(frame[ch], |x, st| st.process(x));
            diffused * wet + frame[ch] * dry
        })
    }
}

/// The stage of one chain.
#[derive(Clone, Debug, Default)]
pub(super) struct DelaySpace {
    stage: Option<Box<Diffuser>>,
    /// Whether the last frame ran through the stage.
    live: bool,
}

impl DelaySpace {
    /// Allocates the lines ahead of the first frame.
    pub(super) fn reserve(&mut self, fs: f32) {
        if self.stage.is_none() {
            self.stage = Some(Box::new(Diffuser::new(fs)));
        }
    }

    /// The effect is off: the next start begins from empty lines.
    pub(super) fn park(&mut self) {
        self.live = false;
    }

    /// Pushes one frame of the delay output through the all-passes.
    #[inline]
    fn process(&mut self, variation: bool, fs: f32, frame: [f32; 2]) -> [f32; 2] {
        let live = std::mem::replace(&mut self.live, true);
        let stage = self
            .stage
            .get_or_insert_with(|| Box::new(Diffuser::new(fs)));
        if !live {
            stage.clear();
        }
        stage.process(variation, frame)
    }
}

impl LayerFxChain {
    /// Whether the delay feedback effect runs as the firmware all-passes on the delay output.
    pub(super) fn delay_space_active(&self) -> bool {
        self.firmware_fx.delay_fb_space
            && self.delay_fx == DelayFeedbackFx::Space
            && !self.organ_unit
    }

    /// The stage after the delay: passes `frame` through unchanged unless `SPACE` is active.
    #[inline]
    pub(super) fn process_delay_space(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.delay_space_active() {
            self.delay_space.park();
            return frame;
        }
        let (variation, fs) = (self.delay_fx_variation, self.sample_rate);
        self.delay_space.process(variation, fs, frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FS: f32 = 43_402.344;

    fn chain(on: bool, fx: DelayFeedbackFx, variation: bool) -> LayerFxChain {
        let mut c = LayerFxChain::new_native(FS);
        c.delay_enabled = true;
        c.delay_time_ms = 20.0;
        c.delay_feedback = 0.5;
        c.delay_mix = 0.5;
        c.delay_fx = fx;
        c.delay_fx_variation = variation;
        c.firmware_fx.delay_fb_space = on;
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
    fn an_impulse_comes_back_after_the_four_delays_with_the_all_pass_gains() {
        // At the piano unit rate every delay is half the synth unit count.
        let mut d = Diffuser::new(FS);
        let out: Vec<[f32; 2]> = (0..300)
            .map(|i| d.process(true, if i == 0 { [0.5, 0.5] } else { [0.0; 2] }))
            .collect();
        let direct = 0.5 * G * G * G * G;
        assert!(out[0].iter().all(|x| (x - direct).abs() < 1e-6));
        // First echo: the first all-pass, through the three gains after it. The line stores the
        // short float of `x (1 - g^2)`.
        for (ch, at) in [(0, 228), (1, 244)] {
            let stored = f32::from_bits(funpack(fpack((0.5 - G * (G * 0.5)).to_bits())));
            assert!(out[1..at].iter().all(|f| f[ch] == 0.0), "channel {ch}");
            assert!((out[at][ch] - stored * G * G * G).abs() < 1e-7);
        }
    }

    #[test]
    fn the_first_type_keeps_the_dry_signal_and_the_variation_is_all_wet() {
        let first = |variation| Diffuser::new(FS).process(variation, [1.0, 1.0])[0];
        let wet = G * G * G * G;
        assert!((first(false) - 0.707 * (wet + 1.0)).abs() < 1e-6);
        assert!((first(true) - wet).abs() < 1e-6);
    }

    #[test]
    fn the_stage_processes_the_whole_delay_output() {
        for variation in [false, true] {
            let out = render(&mut chain(true, DelayFeedbackFx::Space, variation), 6_000);
            // The plain delay, then the same all-passes on its output.
            let plain = render(&mut chain(false, DelayFeedbackFx::Off, variation), 6_000);
            let mut stage = Diffuser::new(FS);
            let want: Vec<[f32; 2]> = plain.iter().map(|&f| stage.process(variation, f)).collect();
            assert_eq!(out, want);
            // The dry note itself changes, before the first repeat.
            assert_ne!(out[100], plain[100]);
        }
    }

    #[test]
    fn other_effects_the_organ_unit_and_the_default_keep_the_engine_path() {
        for fx in [DelayFeedbackFx::Off, DelayFeedbackFx::Vibe] {
            let on = render(&mut chain(true, fx, false), 3_000);
            assert_eq!(on, render(&mut chain(false, fx, false), 3_000), "{fx:?}");
        }
        let organ = |on| {
            let mut c = chain(on, DelayFeedbackFx::Space, false);
            c.organ_unit = true;
            render(&mut c, 3_000)
        };
        assert_eq!(organ(true), organ(false));
        let default = LayerFxChain::new_native(FS);
        assert!(!default.firmware_fx.delay_fb_space);
    }

    #[test]
    fn a_reserved_and_restarted_stage_starts_empty() {
        let mut c = chain(true, DelayFeedbackFx::Space, false);
        c.reserve_firmware_stages();
        assert!(c.delay_space.stage.is_some());
        let first = render(&mut c, 3_000);
        c.delay_enabled = false;
        c.process_delay(0.0, 0.0, 120.0, 1.0 / FS);
        assert!(!c.delay_space.live);
        let mut fresh = Diffuser::new(FS);
        let again = c.delay_space.process(false, FS, [0.25, 0.25]);
        assert_eq!(again, fresh.process(false, [0.25, 0.25]));
        assert!(first.iter().flatten().all(|x| x.is_finite()));
    }
}
