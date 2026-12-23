//! What the firmware delay routine does to the samples it writes into its line, opt-in with
//! `FirmwareFx::delay_line`: a **level ratio** that makes up for the feedback filter's loss, and
//! **packed 16-bit float** storage (`docs/research/fx-delay-line.md`).
//!
//! Per call of `0x1206B0` (two stereo frames at `F`), with `sends` the send matrix output and `fed`
//! the sends after the two all-passes of `kDlyFbkFilt`:
//! `R = clamp(max(P7), 0.01, 1) / max(P9, 0.01)`, `r <- clamp(R (1 - k) + r k, 0.25, 1.5)`,
//! `line = fpack(fed r)`, `P9 = max(P9 d, |fed|)`, `P7 = max(P7 d, |sends|)`.
//!
//! VERIFIED: the order and arithmetic are those of [`super::FwDelay`] (oracle golden vectors);
//! `matches_the_routine_port` runs both and compares the ratio state and the packed line words.
//! In Digital mode the ARM holds the waveshaper mix `c[5]` at 0 and the damping filter at identity;
//! what Analog mode puts there is not part of this stage. ASSUMED: the engine's sample scale is the FX bus scale (the two
//! floors and the cap at 1 are the only scale dependent parts).

use super::fw_delay_analog::{shape, DelayUnit};
use super::fw_short_float::{fpack, funpack};

/// VERIFIED: peak meter decay per call (`c[0xB]`) and ratio smoothing (`c[0xE]`) of the delay
/// context in the FX core 1 image; both are `0x3F7FF2E4`.
const METER_DECAY: f32 = f32::from_bits(0x3F7F_F2E4);
const RATIO_K: f32 = f32::from_bits(0x3F7F_F2E4);
/// VERIFIED: ratio clamps, the ARM's boot words `c[0x25]` and `c[0x24]`.
const RATIO_LO: f32 = 0.25;
const RATIO_HI: f32 = 1.5;
/// VERIFIED: lower clamp of both level estimates, an immediate of the routine.
const FLOOR: f32 = 0.01;
/// VERIFIED (disassembly of `0x1208AF`): the peak meters update once per block of this many
/// stereo frames, at the sample rate of the unit: piano `0x1206B0` runs one block a call, synth
/// `0x1208AF` two. ASSUMED: organ `0x1208D9` likewise.
const FRAMES_PER_BLOCK: f64 = 2.0;
/// VERIFIED: the ratio smoother runs once a call and every unit makes one call a DSP pass,
/// 21,701 a second (`docs/research/fx-unit-rates.md`).
const CALLS_PER_SECOND: f64 = crate::organ::FIRMWARE_FRAME_RATE_HZ / 2.0;

/// The packed storage round trip of one sample.
#[inline]
fn packed(v: f32) -> f32 {
    f32::from_bits(funpack(fpack(v.to_bits())))
}

/// State of the line write stage of one layer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FwDelayLine {
    sends_meter: [f32; 2],
    fed_meter: [f32; 2],
    ratio: [f32; 2],
    /// Coefficients per step of this instance and the host rate they were made for.
    decay: f32,
    k: f32,
    made_for: (f32, DelayUnit),
}

impl Default for FwDelayLine {
    fn default() -> Self {
        Self {
            sends_meter: [0.0; 2],
            fed_meter: [0.0; 2],
            ratio: [1.0; 2],
            decay: METER_DECAY,
            k: RATIO_K,
            made_for: (0.0, DelayUnit::Synth),
        }
    }
}

impl FwDelayLine {
    /// Spreads the coefficients over host frames at `sample_rate`. The three units hold the same
    /// words: the meters decay per block, so twice as fast on a synth unit, and the ratio is
    /// smoothed per call, at the same speed on all.
    pub(super) fn set_rate(&mut self, sample_rate: f32, unit: DelayUnit) {
        if (sample_rate, unit) != self.made_for {
            let fs = f64::from(sample_rate.max(1.0));
            let blocks = unit.frame_rate_hz() / (FRAMES_PER_BLOCK * fs);
            self.decay = f64::from(METER_DECAY).powf(blocks) as f32;
            self.k = f64::from(RATIO_K).powf(CALLS_PER_SECOND / fs) as f32;
            self.made_for = (sample_rate, unit);
        }
    }

    /// The smoothed, clamped ratio from the meters as they stand.
    fn step_ratio(&mut self) -> [f32; 2] {
        let num = self.sends_meter[0]
            .max(self.sends_meter[1])
            .clamp(FLOOR, 1.0);
        let ratio = num / self.fed_meter[0].max(self.fed_meter[1]).max(FLOOR);
        for r in &mut self.ratio {
            *r = (ratio - ratio * self.k + *r * self.k).clamp(RATIO_LO, RATIO_HI);
        }
        self.ratio
    }

    /// One frame: the words the line stores for `fed`, the filtered form of `sends`. With
    /// `saturate` (Analog mode) the levelled sample goes through the shaper before it is packed.
    pub(super) fn process(&mut self, sends: [f32; 2], fed: [f32; 2], saturate: bool) -> [f32; 2] {
        let ratio = self.step_ratio();
        std::array::from_fn(|ch| {
            self.fed_meter[ch] = (self.fed_meter[ch] * self.decay).max(fed[ch].abs());
            self.sends_meter[ch] = (self.sends_meter[ch] * self.decay).max(sends[ch].abs());
            let v = fed[ch] * ratio[ch];
            packed(if saturate { shape(v) } else { v })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::fw_delay::{ctx, DelayIo};
    use super::super::fw_delay_fb::cascade;
    use super::super::fw_short_float::lanes;
    use super::super::FwDelay;
    use super::*;

    #[test]
    fn matches_the_routine_port() {
        // the routine with the ARM's words: no shaper, identity damping, unity matrix
        let mut fw = FwDelay::default();
        for (off, v) in [
            (-0x1B, 1.0),
            (-0x1A, 0.7),
            (-0x19, 0.7),
            (-0xB, 0.97),
            (-0xA, -0.24),
            (-1, 1.0),
            (4, 1.0),
            (ctx::RATIO, 1.0),
            (ctx::RATIO + 1, 1.0),
            (ctx::RATIO_K, RATIO_K),
            (ctx::METER_DECAY, METER_DECAY),
            (ctx::RATIO_HI_LO[0], RATIO_HI),
            (ctx::RATIO_HI_LO[1], RATIO_LO),
        ] {
            fw.set_value(off, v);
        }
        let mut line = vec![0u32; 0x100];
        let mut sends = [0.0f32; 4];
        let mut own = FwDelayLine::default();
        let mut states = [[0.0f32; 2]; 2];
        for call in 0..6000 {
            let x: [f32; 4] = std::array::from_fn(|i| {
                0.4 * ((call * 4 + i) as f32 * 0.21).sin() * if call < 4000 { 1.0 } else { 0.0 }
            });
            let (mut frames, old) = (x, sends);
            fw.process(&mut DelayIo {
                frames: &mut frames,
                sends: &mut sends,
                line: &mut line,
                write_base: 0,
                read_base: 0x80,
                shaper: &[0.0; 3],
                shaper_center: 1,
            });
            // the same call through the kernel, in the routine's order; the routine's all-pass
            // words ramp up from 0 with its parameter smoothers, so take them from its context
            let (a1, a2) = (fw.value(-7), fw.value(-6));
            let ratio = own.step_ratio();
            assert_eq!(ratio[0], fw.value(ctx::RATIO), "call {call}");
            let mut fed = [[0.0f32; 2]; 2];
            for ch in 0..2 {
                for n in 0..2 {
                    fed[n][ch] = cascade(a1, a2, &mut states[ch], old[2 * n + ch]);
                }
                own.fed_meter[ch] = (own.fed_meter[ch] * METER_DECAY)
                    .max(fed[0][ch].abs())
                    .max(fed[1][ch].abs());
            }
            for (n, at) in [0usize, 0x14].into_iter().enumerate() {
                let want = [0, 1].map(|ch| packed(fed[n][ch] * ratio[ch]));
                assert_eq!(lanes(line[at]), want, "call {call} frame {n}");
            }
            for ch in 0..2 {
                own.sends_meter[ch] = (own.sends_meter[ch] * METER_DECAY)
                    .max(sends[ch].abs())
                    .max(sends[2 + ch].abs());
            }
        }
        assert!(
            own.ratio[0] != 1.0,
            "the ratio never moved: {:?}",
            own.ratio
        );
    }

    #[test]
    fn the_ratio_makes_up_for_a_filter_loss_within_its_clamps() {
        let mut st = FwDelayLine::default();
        st.set_rate(48_000.0, DelayUnit::Synth);
        let run = |st: &mut FwDelayLine, loss: f32| {
            for n in 0..480_000 {
                let s = 0.5 * (n as f32 * 0.1).sin();
                st.process([s, s], [s * loss, s * loss], false);
            }
            st.ratio[0]
        };
        assert!((run(&mut st, 0.8) - 1.25).abs() < 0.01);
        assert_eq!(run(&mut st, 0.1), RATIO_HI);
        assert_eq!(run(&mut st, 8.0), RATIO_LO);
    }

    #[test]
    fn the_chain_keeps_the_repeats_up_and_leaves_the_default_alone() {
        use super::super::{DelayFilterMode, FirmwareFx, LayerFxChain};
        let echo = |line: bool| {
            let mut fx = LayerFxChain::new(48_000.0);
            fx.firmware_fx = FirmwareFx {
                delay_fb_filter: true,
                delay_line: line,
                ..FirmwareFx::OFF
            };
            fx.delay_enabled = true;
            fx.delay_mix = 0.8;
            fx.delay_feedback = 0.8;
            fx.delay_filter = DelayFilterMode::Lp;
            fx.snap_delay_time(120.0);
            let time = fx.target_delay_samples(120.0) as usize;
            let mut energy = [0.0f64; 4];
            for n in 0..time * 4 {
                // a short 1.5 kHz burst, above the low-pass corner
                let x = if n < 2400 {
                    0.3 * (n as f32 * 0.196).sin()
                } else {
                    0.0
                };
                let y = fx.process_delay(x, x, 120.0, 1.0 / 48_000.0)[0];
                energy[n / time] += f64::from(y * y);
            }
            energy
        };
        let (off, on) = (echo(false), echo(true));
        assert!(
            on[3] > 2.0 * off[3],
            "third repeat: {} against {}",
            on[3],
            off[3]
        );
        let defaults = LayerFxChain::new(48_000.0).firmware_fx;
        assert!(!defaults.delay_line);
    }

    #[test]
    fn the_meters_decay_per_block_and_the_ratio_is_smoothed_per_call() {
        use DelayUnit::{Organ, Piano, Synth};
        let f = crate::organ::FIRMWARE_FRAME_RATE_HZ;
        for (unit, blocks_per_second) in [(Synth, f), (Piano, f / 2.0), (Organ, f / 2.0)] {
            let mut st = FwDelayLine::default();
            // a change of unit alone must redesign the coefficients
            st.set_rate(48_000.0, Synth);
            st.set_rate(48_000.0, unit);
            st.process([0.5; 2], [0.5; 2], false);
            for _ in 0..4800 {
                st.process([0.0; 2], [0.0; 2], false);
            }
            let want = 0.5 * f64::from(METER_DECAY).powf(blocks_per_second * 0.1);
            let got = f64::from(st.sends_meter[0]);
            assert!((got - want).abs() < 2e-3, "{unit:?}: {got} against {want}");
            // 21,701 calls a second on every unit
            let per_second = f64::from(st.k).powf(48_000.0);
            let want = f64::from(RATIO_K).powf(f / 2.0);
            assert!(
                (per_second / want - 1.0).abs() < 0.02,
                "{unit:?}: {per_second}"
            );
        }
    }

    #[test]
    fn storage_is_the_sixteen_bit_float() {
        for v in [0.0f32, 0.5, -0.25, 1.0, 0.123_456_7, -3.9] {
            let p = packed(v);
            assert!((p - v).abs() <= v.abs() / 4000.0, "{v} -> {p}");
        }
        assert_ne!(packed(0.123_456_7), 0.123_456_7);
    }
}
