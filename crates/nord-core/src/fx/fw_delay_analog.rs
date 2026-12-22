//! What `kDlyMode` Analog adds to the firmware delay, opt-in with `FirmwareFx::delay_analog_fw`:
//! a soft asymmetric **saturation** on every sample written into the line, a fixed **low-pass** on
//! the wet output (its cutoff depends on the engine type of the unit) and a **pole-smoothed delay
//! time**. Digital mode has none of them (`docs/research/fx-delay-analog.md`).
//!
//! VERIFIED (ARM harness, `tools/fx_delay_analog.py words`): switching the mode writes the
//! waveshaper mix `c[5] = 1` and the damping words `b0 b1 a` = `c[-1] c[0] c[1]`, the same for
//! every value of the other delay knobs.

use crate::organ::FIRMWARE_FRAME_RATE_HZ;

/// The engine type whose FX unit runs a chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DelayUnit {
    Organ,
    Piano,
    #[default]
    Synth,
}

impl DelayUnit {
    /// VERIFIED: the sample rate of the unit's stream. Synth units run at twice the DSP frame
    /// rate, piano and organ units at it (the ARM delay time method writes twice the samples
    /// for a synth unit, `tools/fx_delay_unit_rate.py`, `docs/research/fx-unit-rates.md`).
    pub(super) const fn frame_rate_hz(self) -> f64 {
        match self {
            Self::Synth => 2.0 * FIRMWARE_FRAME_RATE_HZ,
            Self::Piano | Self::Organ => FIRMWARE_FRAME_RATE_HZ,
        }
    }

    /// VERIFIED: the damping pole `a` (`c[1]`, with `b0 = b1 = (1 - a) / 2`) the ARM writes per
    /// unit; at [`Self::frame_rate_hz`] 4.92, 4.92 and 10.85 kHz.
    const fn damping_pole(self) -> f32 {
        match self {
            Self::Synth => f32::from_bits(0x3F31_E8F4),
            Self::Piano => f32::from_bits(0x3EEA_5D33),
            Self::Organ => 0.0,
        }
    }
}

/// VERIFIED: `0x3E99999A` (0.3) and `0x406429FB`, the input and output scales of the shaper in
/// routine `0x1206B0`; `c[-0xC]`, the input clip bound of the delay context.
const INPUT_SCALE: f32 = f32::from_bits(0x3E99_999A);
const OUTPUT_SCALE: f32 = f32::from_bits(0x4064_29FB);
const BOUND: f32 = 0.99993;

/// VERIFIED (fitted law): degree 7 fit of the 1025 entry table at `c[6]`, constant first, max
/// error 1.7e-6 (`python tools/fx_delay_analog.py check core1_sram.bin`).
const LAW: [f32; 8] = [
    0.0, 0.919_995, -0.172_017, -0.092_643, 0.010_366, 0.011_907, -0.000_015, -0.000_925,
];

/// VERIFIED: the per-frame pole of the delay time (`c[0x19]`, `0x3F7FEBDF`), written by the ARM
/// for the organ unit, so per organ frame: a time constant of 75 ms. ASSUMED: piano and synth
/// units glide with the same time constant; their time words are not in the context.
const TIME_POLE: f32 = f32::from_bits(0x3F7F_EBDF);

/// The saturation of one sample. ASSUMED: the engine's sample scale is the FX bus scale.
#[inline]
pub(super) fn shape(v: f32) -> f32 {
    let x = (INPUT_SCALE * v).clamp(-BOUND, BOUND);
    OUTPUT_SCALE * LAW.iter().rev().fold(0.0, |y, &c| y * x + c)
}

/// Low-pass state and rate-dependent coefficients of one layer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct FwDelayAnalog {
    z: [f32; 2],
    a: f32,
    time_pole: f32,
    made_for: (f32, DelayUnit),
}

impl FwDelayAnalog {
    /// Redesigns for the host rate, keeping the cutoff in Hz and the time constant in seconds.
    pub(super) fn set_rate(&mut self, sample_rate: f32, unit: DelayUnit) {
        if self.made_for == (sample_rate, unit) {
            return;
        }
        let fs = f64::from(sample_rate.max(8000.0));
        let dsp_a = f64::from(unit.damping_pole());
        let cutoff =
            ((1.0 - dsp_a) / (1.0 + dsp_a)).atan() * unit.frame_rate_hz() / std::f64::consts::PI;
        let t = (std::f64::consts::PI * (cutoff / fs).min(0.49)).tan();
        self.a = ((1.0 - t) / (1.0 + t)) as f32;
        self.time_pole = f64::from(TIME_POLE).powf(DelayUnit::Organ.frame_rate_hz() / fs) as f32;
        self.made_for = (sample_rate, unit);
    }

    /// One step of the delay time towards `target` samples.
    #[inline]
    pub(super) fn time(&self, current: f32, target: f32) -> f32 {
        target + (current - target) * self.time_pole
    }

    /// What Digital mode leaves behind: its damping words are the identity, so the state is zero.
    pub(super) fn clear(&mut self) {
        self.z = [0.0; 2];
    }

    /// The low-pass of the wet output, one stereo frame.
    #[inline]
    pub(super) fn damp(&mut self, x: [f32; 2]) -> [f32; 2] {
        let b = (1.0 - self.a) / 2.0;
        std::array::from_fn(|ch| {
            let y = b * x[ch] + self.z[ch];
            self.z[ch] = b * x[ch] + self.a * y;
            y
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
    fn the_chain_changes_only_in_analog_mode() {
        use super::super::{FirmwareFx, LayerFxChain};
        let render = |analog_mode: bool, flag: bool| -> Vec<f32> {
            let mut fx = LayerFxChain::new(48_000.0);
            fx.firmware_fx = FirmwareFx {
                delay_fb_filter: true,
                delay_analog_fw: flag,
                ..FirmwareFx::OFF
            };
            fx.delay_enabled = true;
            fx.delay_analog = analog_mode;
            fx.delay_mix = 0.8;
            fx.delay_feedback = 0.6;
            fx.snap_delay_time(120.0);
            (0..96_000)
                .map(|n| {
                    let x = if n < 4800 {
                        0.8 * (n as f32 * 1.05).sin()
                    } else {
                        0.0
                    };
                    fx.process_delay(x, x, 120.0, 1.0 / 48_000.0)[0]
                })
                .collect()
        };
        assert_eq!(render(false, false), render(false, true), "digital");
        let (old, new) = (render(true, false), render(true, true));
        assert_ne!(old, new);
        // the 8 kHz repeats come out darker than the digital ones (synth unit, 4.92 kHz)
        let energy = |v: &[f32]| v[4800..].iter().map(|s| f64::from(s * s)).sum::<f64>();
        let digital = render(false, true);
        assert!(energy(&new) < 0.3 * energy(&digital));
        assert!(!LayerFxChain::new(48_000.0).firmware_fx.delay_analog_fw);
    }

    #[test]
    fn the_delay_line_port_saturates_what_it_stores_in_analog_mode() {
        use super::super::{FirmwareFx, LayerFxChain};
        let render = |analog_fw: bool| -> Vec<f32> {
            let mut fx = LayerFxChain::new(48_000.0);
            fx.firmware_fx = FirmwareFx {
                delay_fb_filter: true,
                delay_line: true,
                delay_analog_fw: analog_fw,
                ..FirmwareFx::OFF
            };
            fx.delay_enabled = true;
            fx.delay_analog = true;
            fx.delay_mix = 0.8;
            fx.delay_feedback = 0.6;
            fx.snap_delay_time(120.0);
            (0..48_000)
                .map(|n| {
                    let x = if n < 4800 {
                        0.8 * (n as f32 * 1.05).sin()
                    } else {
                        0.0
                    };
                    fx.process_delay(x, x, 120.0, 1.0 / 48_000.0)[0]
                })
                .collect()
        };
        let (engine, firmware) = (render(false), render(true));
        assert_ne!(engine, firmware);
        assert!(firmware.iter().all(|s| s.is_finite()));
        assert!(firmware[4800..].iter().any(|s| s.abs() > 1e-3), "repeats");
    }

    #[test]
    fn a_stretch_of_digital_mode_leaves_no_analog_filter_state() {
        use super::super::{FirmwareFx, LayerFxChain};
        let mut fx = LayerFxChain::new(48_000.0);
        fx.firmware_fx = FirmwareFx {
            delay_fb_filter: true,
            delay_analog_fw: true,
            ..FirmwareFx::OFF
        };
        fx.delay_enabled = true;
        fx.delay_analog = true;
        fx.delay_mix = 0.8;
        fx.delay_feedback = 0.0;
        fx.snap_delay_time(120.0);
        let time = fx.target_delay_samples(120.0) as usize;
        let step = |fx: &mut LayerFxChain, x: f32| fx.process_delay(x, x, 120.0, 1.0 / 48_000.0)[0];
        // a constant input, cut off while the first repeat is at the output
        for n in 0..time + 2400 {
            step(&mut fx, if n < 4800 { 0.5 } else { 0.0 });
        }
        fx.delay_analog = false;
        for _ in 0..time * 3 {
            step(&mut fx, 0.0);
        }
        fx.delay_analog = true;
        let first = step(&mut fx, 0.0);
        assert!(first.abs() < 1e-6, "stale wet output {first}");
    }

    #[test]
    fn the_engine_gives_each_chain_its_unit() {
        let e = crate::engine::Stage4Engine::new(48_000.0);
        let units: Vec<DelayUnit> = e.fx_chains.iter().map(|c| c.delay_unit).collect();
        use DelayUnit::{Organ, Piano, Synth};
        assert_eq!(units, [Organ, Organ, Piano, Piano, Synth, Synth, Synth]);
    }

    #[test]
    fn the_law_saturates_the_positive_side_first() {
        assert_eq!(shape(0.0), 0.0);
        assert!((shape(1e-3) / 1e-3 - 0.984).abs() < 1e-3);
        assert!(shape(3.0) < 2.3 && shape(-3.0) < -3.1);
        assert_eq!(shape(100.0), shape(4.0));
    }

    #[test]
    fn the_shaper_matches_the_routine_port_with_the_same_table() {
        // a table made from the law, run through the verified routine with the mix at 1
        let table: Vec<f32> = (-512..=512)
            .map(|i| shape(i as f32 / 512.0 / INPUT_SCALE) / OUTPUT_SCALE)
            .collect();
        let mut fw = FwDelay::default();
        // unity matrix input, shaper mix and ratio at 1 with their smoothers settled
        for (off, v) in [
            (-0x1B, 1.0),
            (-0x14, 1.0),
            (4, 1.0),
            (5, 1.0),
            (-0x1F, 1.0),
            (ctx::SHAPER_BOUND, BOUND),
            (ctx::RATIO, 1.0),
            (ctx::RATIO + 1, 1.0),
            (ctx::RATIO_HI_LO[0], 1.0),
            (ctx::RATIO_HI_LO[1], 1.0),
        ] {
            fw.set_value(off, v);
        }
        for (off, word) in ctx::SHAPER_FIX.into_iter().zip([31i32, 0x589, -31]) {
            fw.set_value(off, f32::from_bits(word as u32));
        }
        let mut line = vec![0u32; 0x100];
        let old = [3.6f32, -3.6, -2.4, 9.0];
        let mut sends = old;
        fw.process(&mut DelayIo {
            frames: &mut [0.0; 4],
            sends: &mut sends,
            line: &mut line,
            write_base: 0,
            read_base: 0x80,
            shaper: &table,
            shaper_center: 512,
        });
        let mut states = [[0.0f32; 2]; 2];
        for (n, at) in [0usize, 0x14].into_iter().enumerate() {
            let got = lanes(line[at]);
            for ch in 0..2 {
                let fed = cascade(0.0, 0.0, &mut states[ch], old[2 * n + ch]);
                let want = shape(fed);
                assert!(
                    (got[ch] - want).abs() < 2e-3 * want.abs().max(0.1),
                    "frame {n} ch {ch}: fed {fed}, {} against {want}",
                    got[ch]
                );
            }
        }
    }

    #[test]
    fn the_low_pass_has_the_firmware_cutoff_per_unit() {
        for (unit, hz) in [
            (DelayUnit::Synth, 4920.0),
            // the synth word at twice the rate gives the piano word's cutoff
            (DelayUnit::Piano, 4920.0),
            (DelayUnit::Organ, 10_850.0),
        ] {
            let mut st = FwDelayAnalog::default();
            st.set_rate(48_000.0, unit);
            let w = std::f32::consts::TAU * hz / 48_000.0;
            let peak = (0..48_000)
                .map(|n| st.damp([(w * n as f32).sin(); 2])[0])
                .skip(1000)
                .fold(0.0f32, |m, v| m.max(v.abs()));
            assert!((peak - 0.707).abs() < 0.02, "{unit:?}: {peak}");
            let dc = (0..2000).map(|_| st.damp([1.0; 2])[0]).last().unwrap();
            assert!((dc - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn the_time_glides_with_the_organ_time_constant() {
        let mut st = FwDelayAnalog::default();
        st.set_rate(48_000.0, DelayUnit::Organ);
        // 75 ms at any host rate: an organ frame is a DSP frame
        let mut t = 0.0;
        for _ in 0..(0.075 * 48_000.0) as usize {
            t = st.time(t, 1000.0);
        }
        assert!((t - 632.0).abs() < 8.0, "{t}");
    }
}
