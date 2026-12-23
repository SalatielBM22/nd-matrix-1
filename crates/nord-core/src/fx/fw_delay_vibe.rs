//! The delay feedback effect `VIBE` of the booted firmware (`kDlyFbFxType` 4 and 5), opt-in
//! through `FirmwareFx::delay_fb_vibe` (`--fx-delay-fb-vibe`).
//!
//! The delay unit installs a second stage after the delay, on the same buffer: `0x124562`, on a
//! synth unit (4 frames per call) and on a piano unit (2 frames per call). Per channel it is three
//! identical state variable all-passes in series, fully wet, whose frequency an LFO sweeps once
//! per call. Type 5 (the variation) is slower and runs the right channel half a cycle apart. It
//! processes the whole delay output once, outside the feedback loop: dry plus repeats.
//! `kDlyFbkAmt` sets the sweep depth; the delay mix changes none of its words.
//!
//! VERIFIED: the words are those the ARM writes and the boot script holds
//! (`tools/fx_delay_vibe.py words`), and the structure matches the routine run alone on the live
//! oracle (`tools/fx_delay_vibe.py compare`, `docs/research/fx-delay-vibe.md`). ASSUMED on
//! hardware: that the dry note is swept too. ASSUMED: the piano unit words on every layer (a
//! synth unit's centre sits 2.6 % higher).

use super::{DelayFeedbackFx, LayerFxChain};

/// Frame rate the piano unit words belong to.
const UNIT_RATE: f32 = 43_402.344;
/// Calls per second: one per 2 piano frames (and per 4 synth frames). VERIFIED (D197).
const CALL_RATE: f32 = 0.5 * UNIT_RATE;
/// LFO phase step per call of the two types, `c[-30]`. VERIFIED.
const STEP: [u32; 2] = [0x0009_C400, 0x0005_1400];
/// Phase of the right channel against the left, `c[-28]`. VERIFIED.
const OFFSET: [u32; 2] = [0, 0x8000_0000];
/// Gain of the squared phase ahead of the clip, `c[-22]`. VERIFIED.
const SHAPE: f32 = f32::from_bits(0x3FC9_006A);
/// Sweep gain `c[-26]`, centre `c[-25]` and damping `c[-23]` of the sections, piano unit boot
/// script (`c[-24]`, the damping slope, is 0). VERIFIED.
const GAIN: f32 = f32::from_bits(0x3D80_0000);
const CENTRE: f32 = f32::from_bits(0x3D9F_F2E5);
const DAMPING: f32 = f32::from_bits(0x3FBE_00D2);

/// Sweep depth `c[-27]` of `kDlyFbkAmt`: `(70 - ceil(30 v / 127)) / 128`. VERIFIED at all 128
/// values.
fn depth(feedback: f32) -> f32 {
    let v = (feedback.clamp(0.0, 1.0) * 127.0).round() as u32;
    (70 - (30 * v).div_ceil(127)) as f32 / 128.0
}

/// The sweep in `[-1, 1]` of a phase: a squared ramp, clipped.
fn lfo(phase: u32) -> f32 {
    let p = phase as i32 as f32 * (1.0 / 2_147_483_648.0);
    let s = (p * p * SHAPE).min(1.0);
    s + s - 1.0
}

/// One state variable all-pass with `[band, low]` state.
#[inline]
fn section(x: f32, state: &mut [f32; 2], a: f32, b: f32) -> f32 {
    let [band, low] = *state;
    let low = low + band * a;
    let high = x - low - band * b;
    let new_band = high * a + band;
    *state = [new_band, low];
    low + high - new_band * b
}

/// The stage of one chain. Fixed size: nothing to allocate.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct DelayVibe {
    /// `[band, low]` of the three sections, per channel.
    states: [[[f32; 2]; 3]; 2],
    phase: u32,
    /// Calls due, in calls; a call is made when it reaches 1.
    due: f32,
    /// Sweep frequency of each channel for the running call, at the engine rate.
    freq: [f32; 2],
    /// Whether the last frame ran through the stage.
    live: bool,
}

impl DelayVibe {
    /// The effect is off: the next start begins from a clean state.
    pub(super) fn park(&mut self) {
        self.live = false;
    }

    /// Pushes one frame of the delay output through the sections.
    #[inline]
    fn process(&mut self, variation: bool, feedback: f32, fs: f32, frame: [f32; 2]) -> [f32; 2] {
        if !self.live {
            *self = Self {
                due: 1.0,
                live: true,
                ..Self::default()
            };
        }
        let v = usize::from(variation);
        if self.due >= 1.0 {
            while self.due >= 1.0 {
                self.due -= 1.0;
                self.phase = self.phase.wrapping_add(STEP[v]);
            }
            let d = depth(feedback);
            self.freq = std::array::from_fn(|ch| {
                let phase = self.phase.wrapping_add(OFFSET[v] * ch as u32);
                // The same frequency in Hz at the engine rate (small angles).
                (CENTRE + lfo(phase) * d * GAIN) * (UNIT_RATE / fs)
            });
        }
        self.due += CALL_RATE / fs;
        std::array::from_fn(|ch| {
            let a = self.freq[ch];
            self.states[ch]
                .iter_mut()
                .fold(frame[ch], |x, state| section(x, state, a, DAMPING))
        })
    }
}

impl LayerFxChain {
    /// Whether the delay feedback effect runs as the firmware all-pass sweep on the delay output.
    pub(super) fn delay_vibe_active(&self) -> bool {
        self.firmware_fx.delay_fb_vibe && self.delay_fx == DelayFeedbackFx::Vibe && !self.organ_unit
    }

    /// The stage after the delay: passes `frame` through unchanged unless `VIBE` is active.
    #[inline]
    pub(super) fn process_delay_vibe(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.delay_vibe_active() {
            self.delay_vibe.park();
            return frame;
        }
        let (variation, feedback, fs) =
            (self.delay_fx_variation, self.delay_knob(), self.sample_rate);
        self.delay_vibe.process(variation, feedback, fs, frame)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `input` at the piano unit rate and checks `(index, left, right)` of the output
    /// against the Python model that matches the oracle (`tools/fx_delay_vibe.py`).
    fn check(variation: bool, feedback: f32, input: fn(usize) -> f32, want: &[(usize, f32, f32)]) {
        let mut stage = DelayVibe::default();
        let last = want.iter().map(|w| w.0).max().unwrap_or(0);
        for i in 0..=last {
            let x = input(i);
            let [l, r] = stage.process(variation, feedback, UNIT_RATE, [x, x]);
            if let Some(w) = want.iter().find(|w| w.0 == i) {
                assert!((l - w.1).abs() <= 1e-6 * w.1.abs().max(1e-3), "{i}: {l}");
                assert!((r - w.2).abs() <= 1e-6 * w.2.abs().max(1e-3), "{i}: {r}");
            }
        }
    }

    fn impulse(i: usize) -> f32 {
        if i == 0 {
            0.5
        } else {
            0.0
        }
    }

    fn clicks(i: usize) -> f32 {
        if i.is_multiple_of(97) {
            0.5
        } else {
            0.0
        }
    }

    #[test]
    fn the_first_type_matches_the_model_and_keeps_the_channels_together() {
        check(
            false,
            0.0,
            impulse,
            &[
                (0, 0.408_444_1, 0.408_444_1),
                (3, -0.102_611_57, -0.102_611_57),
                (200, 0.008_915_111, 0.008_915_111),
            ],
        );
        check(
            false,
            0.0,
            clicks,
            &[
                (9_700, 0.358_146_46, 0.358_146_46),
                (19_400, 0.295_501_5, 0.295_501_5),
            ],
        );
    }

    #[test]
    fn the_variation_runs_the_right_channel_apart() {
        check(
            true,
            1.0,
            impulse,
            &[
                (0, 0.380_599_95, 0.312_596_74),
                (3, -0.104_106_72, -0.059_477_47),
            ],
        );
        check(
            true,
            1.0,
            clicks,
            &[
                (9_700, 0.337_664_63, 0.367_062_03),
                (19_400, 0.358_614_12, 0.357_756_35),
            ],
        );
    }

    #[test]
    fn the_depth_follows_the_feedback_and_the_sweep_is_bounded() {
        assert_eq!(depth(0.0), 70.0 / 128.0);
        assert_eq!(depth(64.0 / 127.0), 54.0 / 128.0);
        assert_eq!(depth(1.0), 40.0 / 128.0);
        assert_eq!(lfo(0), -1.0);
        assert_eq!((lfo(0x7FFF_FFFF), lfo(0x8000_0000)), (1.0, 1.0));
        assert!((0..4_000u32).all(|i| lfo(i.wrapping_mul(1_073_741)).abs() <= 1.0));
    }

    #[test]
    fn at_the_engine_rate_the_sweep_keeps_its_speed_and_a_restart_is_clean() {
        let mut fast = DelayVibe::default();
        let mut unit = DelayVibe::default();
        for _ in 0..48_000 {
            fast.process(false, 0.5, 48_000.0, [0.1, 0.1]);
        }
        for _ in 0..43_402 {
            unit.process(false, 0.5, UNIT_RATE, [0.1, 0.1]);
        }
        let apart = fast.phase.wrapping_sub(unit.phase) as i32;
        assert!(apart.unsigned_abs() <= 2 * STEP[0], "{apart}");
        fast.park();
        let again = fast.process(false, 0.5, 48_000.0, [0.25, 0.25]);
        let fresh = DelayVibe::default().process(false, 0.5, 48_000.0, [0.25, 0.25]);
        assert_eq!(again, fresh);
    }

    #[test]
    fn the_stage_processes_the_whole_delay_output() {
        let render = |on, fx| {
            let mut c = LayerFxChain::new_native(48_000.0);
            c.delay_enabled = true;
            c.delay_time_ms = 20.0;
            (c.delay_feedback, c.delay_mix) = (0.5, 0.5);
            c.delay_fx = fx;
            c.firmware_fx.delay_fb_vibe = on;
            (0..4_000)
                .map(|i| {
                    let x = if i < 400 { clicks(i) } else { 0.0 };
                    c.process_delay(x, x, 120.0, 1.0 / 48_000.0)
                })
                .collect::<Vec<_>>()
        };
        let plain = render(false, DelayFeedbackFx::Off);
        let mut stage = DelayVibe::default();
        let want: Vec<[f32; 2]> = plain
            .iter()
            .map(|&f| stage.process(false, 0.5, 48_000.0, f))
            .collect();
        let got = render(true, DelayFeedbackFx::Vibe);
        assert_eq!(got, want);
        // The dry note itself is swept, before the first repeat.
        assert_ne!(got[0], plain[0]);
    }

    #[test]
    fn only_the_switch_with_vibe_off_the_organ_unit_replaces_the_engine_effect() {
        let chain = |on, fx, organ| {
            let mut c = LayerFxChain::new_native(48_000.0);
            c.firmware_fx.delay_fb_vibe = on;
            c.delay_fx = fx;
            c.organ_unit = organ;
            c
        };
        assert!(chain(true, DelayFeedbackFx::Vibe, false).delay_vibe_active());
        for mut c in [
            chain(false, DelayFeedbackFx::Vibe, false),
            chain(true, DelayFeedbackFx::Space, false),
            chain(true, DelayFeedbackFx::Vibe, true),
        ] {
            assert!(!c.delay_vibe_active());
            assert_eq!(c.process_delay_vibe([0.3, -0.3]), [0.3, -0.3]);
        }
        assert!(!LayerFxChain::new_native(48_000.0).firmware_fx.delay_fb_vibe);
    }
}
