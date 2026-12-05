//! Vox output stage `0x1229B3`: three 2-tap sections, two smoothed gains, fixed scale.
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.7; method `docs/research/organ-post-stage.md`
//! section 4 and `organ-model-paths.md` section 4. The weighted sum of the 96-word post-stage
//! block is formed by [`super::vox_source::VoxSource`]; this module is what follows it:
//!
//! ```text
//! section i:  out = (T b0 + out' a0) + (T b1 + T' a1)           (T = input, ' = previous frame)
//! chain:      T -> section 1 -> section 2 -> section 3
//! gains:      g1 += 0.001 (G0 - g1),  g2 += 0.001 (G1 - g2)
//! output:     y = (out_3 g1 + out_1 g2) * 0.090075 * gain
//! ```
//!
//! The coefficients are the image values of the parameter block. The gain targets `G0`, `G1` are
//! written by the ARM: the install writes `1.0` and `0` (so `y = out_3 * 0.090075 * gain`), and the
//! Vox tone / wave word (drawbar 9, value 0..8) writes the pair of [`TONE_TARGETS`], which mixes the
//! DC-blocked, unfiltered path `out_1` in against the low-passed `out_3`
//! (`docs/research/organ-vox-tone.md`). The sections are
//! defined per firmware frame; they are mapped to the engine rate with the bilinear transform of
//! their analog equivalent, which is the identity at the firmware frame rate.

use super::lane_mix::FIRMWARE_FRAME_RATE_HZ;

/// VERIFIED: fixed output scale of `0x1229B3` (`0x3DB8793E`, `tools/organ_post_ref.py` `K009008`).
pub const OUTPUT_SCALE: f32 = 0.090_075;
/// VERIFIED: smoothing step of both output gains per firmware frame (`0x3A83126F`).
const GAIN_STEP: f64 = 0.001;
/// VERIFIED: gain targets after the ARM install of model 1 (`G + 0 = 1.0`, `G + 1 = 0`,
/// `docs/research/organ-model-paths.md` section 4).
const GAIN_TARGETS: [f32; 2] = [1.0, 0.0];

/// VERIFIED: gain targets `(G + 0, G + 1)` the ARM sends for the Vox tone / wave word (drawbar 9,
/// value `v` = 0..8). Source: the nine cases at `0xC0228E58` of the setter `0xC0228E00` (OS v1.66
/// `bank0_CODE`, `python tools/arm_vox_tone.py <bank0_CODE.bin>`, test
/// `tone_value_zero_is_the_install_state_and_the_table_is_the_arm_literal_pool`): `G + 0` is the
/// 23-bit integer of `r1` over `2^23`, `G + 1` the float literal stored at `[this + 0xDE8]`.
/// Value 0 equals the install state; the table is exact (bit for bit), the DSP targets of
/// record 0 are `DM(0x95FC6)` and `DM(0x95FC7)`.
pub const TONE_TARGETS: [[f32; 2]; 9] = [
    [1.0, 0.0],
    [1.0, f32::from_bits(0x3D29_C50B)],
    [0x55_59EE as f32 / 8_388_608.0, f32::from_bits(0x3DA6_1595)],
    [0x55_59EE as f32 / 8_388_608.0, f32::from_bits(0x3E2E_19A1)],
    [0x55_59EE as f32 / 8_388_608.0, f32::from_bits(0x3E80_500D)],
    [0x39_E775 as f32 / 8_388_608.0, f32::from_bits(0x3E80_500D)],
    [0x26_85A9 as f32 / 8_388_608.0, f32::from_bits(0x3E80_500D)],
    [0x1B_9E7B as f32 / 8_388_608.0, f32::from_bits(0x3E80_500D)],
    [0.0, f32::from_bits(0x3EC0_6DB5)],
];
/// The image default of the gain word `DM(G + 0xB)`; the value the ARM boot writes (0.6199) is applied
/// by `VoxSource` (`OUTPUT_LEVEL`), so this module stays comparable to the golden model.
const GAIN_WORD: f32 = 1.0;

/// VERIFIED (image parameter block, `sharc-chain --dump 0xE2CC0:64`): section coefficients
/// `(a0, a1, b0, b1)` per firmware frame. Section 1 is a DC-blocking high-pass
/// (`y = 0.9944 (x - x') + 0.9891 y'`), sections 2 and 3 low-passes with DC gain 0.957.
pub const SECTIONS: [[f32; 4]; 3] = [
    [0.9891, -0.9944, 0.9944, 0.0],
    [0.9514, 0.0305, 0.0161, 0.0],
    [0.8348, 0.1035, 0.0546, 0.0],
];

/// One section in direct form: `y = bx x + bz x' + a y'`.
#[derive(Debug, Clone, Copy, Default)]
struct Section {
    bx: f32,
    bz: f32,
    a: f32,
    prev_in: f32,
    prev_out: f32,
}

impl Section {
    /// Section `(a0, a1, b0, b1)` of the firmware frame rate mapped to `fs`.
    fn design(coef: [f32; 4], fs: f64) -> Self {
        let [a0, a1, b0, b1] = coef.map(f64::from);
        // H(z) = (B0 + B1 z^-1) / (1 - a0 z^-1), B0 = b0 + b1, B1 = a1; analog equivalent by the
        // bilinear transform at F, back to z at fs: (n1 s + n0) / (d1 s + d0)
        let (big_b0, big_b1) = (b0 + b1, a1);
        let f2 = 2.0 * FIRMWARE_FRAME_RATE_HZ;
        let (n1, n0) = (big_b0 - big_b1, f2 * (big_b0 + big_b1));
        let (d1, d0) = (1.0 + a0, f2 * (1.0 - a0));
        let s2 = 2.0 * fs;
        let den = d1 * s2 + d0;
        Self {
            bx: ((n1 * s2 + n0) / den) as f32,
            bz: ((n0 - n1 * s2) / den) as f32,
            a: ((d1 * s2 - d0) / den) as f32,
            prev_in: 0.0,
            prev_out: 0.0,
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        let y = flush(self.bx * x + self.bz * self.prev_in + self.a * self.prev_out);
        self.prev_in = x;
        self.prev_out = y;
        y
    }
}

/// Flushes denormals and vanishing tails to zero (the tails decay geometrically).
#[inline]
fn flush(v: f32) -> f32 {
    if v.abs() < 1e-20 {
        0.0
    } else {
        v
    }
}

/// The three sections and the two smoothed gains.
#[derive(Debug, Clone)]
pub struct VoxOutput {
    sections: [Section; 3],
    gains: [f32; 2],
    targets: [f32; 2],
    gain_step: f32,
}

impl VoxOutput {
    /// Output stage for engine rate `fs`, gains settled at their targets (ASSUMED start state).
    pub fn new(fs: f32) -> Self {
        let mut o = Self {
            sections: [Section::default(); 3],
            gains: GAIN_TARGETS,
            targets: GAIN_TARGETS,
            gain_step: 0.0,
        };
        o.set_sample_rate(fs);
        o
    }

    /// Selects the gain targets of the tone / wave word `v` (0..8, larger values clamp to 8). The
    /// gains glide to them at the firmware smoothing rate, as `DM(G + 0 / 1)` do.
    pub fn set_tone(&mut self, v: u8) {
        self.targets = TONE_TARGETS[usize::from(v.min(8))];
    }

    /// Re-derives the section coefficients and the gain smoothing for `fs` (keeps the states).
    pub fn set_sample_rate(&mut self, fs: f32) {
        let fs = f64::from(fs.max(8000.0));
        for (s, c) in self.sections.iter_mut().zip(SECTIONS) {
            let fresh = Section::design(c, fs);
            *s = Section {
                prev_in: s.prev_in,
                prev_out: s.prev_out,
                ..fresh
            };
        }
        // same time constant in seconds: 1 - (1 - 0.001)^(F / fs)
        self.gain_step = (1.0 - (1.0 - GAIN_STEP).powf(FIRMWARE_FRAME_RATE_HZ / fs)) as f32;
    }

    /// One frame: `t` is the weighted sum of the note block; returns the output sample.
    pub fn process(&mut self, t: f32) -> f32 {
        let out1 = self.sections[0].process(t);
        let out2 = self.sections[1].process(out1);
        let out3 = self.sections[2].process(out2);
        for (g, target) in self.gains.iter_mut().zip(self.targets) {
            *g += self.gain_step * (target - *g);
        }
        (out3 * self.gains[0] + out1 * self.gains[1]) * OUTPUT_SCALE * GAIN_WORD
    }

    /// `true` once every section state has decayed to zero (silence test).
    pub fn is_idle(&self) -> bool {
        self.sections
            .iter()
            .all(|s| s.prev_in == 0.0 && s.prev_out == 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::vox_golden as g;
    use super::*;
    use std::f64::consts::PI;

    fn gain_at(fs: f32, hz: f64) -> f64 {
        let mut o = VoxOutput::new(fs);
        let n = (fs as usize) * 2;
        let (mut re, mut im, mut cnt) = (0.0f64, 0.0f64, 0usize);
        for i in 0..n {
            let w = 2.0 * PI * hz * i as f64 / f64::from(fs);
            let y = f64::from(o.process(w.sin() as f32));
            if i > n / 2 {
                re += y * w.sin();
                im += y * w.cos();
                cnt += 1;
            }
        }
        2.0 * re.hypot(im) / cnt as f64 / f64::from(OUTPUT_SCALE)
    }

    #[test]
    fn golden_output_matches_the_python_model() {
        // tools/organ_vox_golden.py: organ_post_ref.output_stage with the image sections,
        // weight 1 on a single note word, input = G_INPUT
        let mut o = VoxOutput::new(FIRMWARE_FRAME_RATE_HZ as f32);
        for (i, (&x, &want)) in g::OUT_INPUT.iter().zip(g::OUT_EXPECTED.iter()).enumerate() {
            let y = o.process(x);
            assert!((y - want).abs() < 1e-6, "frame {i}: {y} vs {want}");
        }
    }

    /// `|H|` of the three sections of the firmware frame rate at `hz`.
    fn analytic_gain(hz: f64) -> f64 {
        let w = 2.0 * PI * hz / FIRMWARE_FRAME_RATE_HZ;
        SECTIONS
            .iter()
            .map(|&[a0, a1, b0, b1]| {
                let (a0, a1, b0, b1) = (f64::from(a0), f64::from(a1), f64::from(b0), f64::from(b1));
                let num = ((b0 + b1) + a1 * w.cos()).hypot(-a1 * w.sin());
                let den = (1.0 - a0 * w.cos()).hypot(a0 * w.sin());
                num / den
            })
            .product()
    }

    #[test]
    fn dc_is_blocked_and_the_response_is_the_section_product() {
        let fw = FIRMWARE_FRAME_RATE_HZ as f32;
        // DC: the first section has a zero at z = 1
        let mut o = VoxOutput::new(fw);
        let mut y = 0.0;
        for _ in 0..200_000 {
            y = o.process(1.0);
        }
        assert!(y.abs() < 1e-4, "dc leaks {y}");
        // a band-pass shape: 0.12 at 10 Hz (DC blocker), peak 0.75 near 150 Hz, 0.23 at 1 kHz
        // (the two low-pass sections have corners near 340 Hz and 1.1 kHz)
        for hz in [150.0, 1000.0, 5000.0] {
            let (m, want) = (gain_at(fw, hz), analytic_gain(hz));
            assert!((m / want - 1.0).abs() < 0.02, "{hz} Hz: {m} vs {want}");
        }
        assert!((analytic_gain(150.0) - 0.7456).abs() < 1e-3);
        assert!((analytic_gain(10.0) - 0.1208).abs() < 1e-3);
        assert!((analytic_gain(1000.0) - 0.23).abs() < 0.02);
    }

    #[test]
    fn corner_frequencies_are_the_same_in_hz_at_every_engine_rate() {
        for hz in [15.0, 200.0, 2000.0, 8000.0, 15_000.0] {
            let a = gain_at(FIRMWARE_FRAME_RATE_HZ as f32, hz);
            let b = gain_at(48_000.0, hz);
            // bilinear without pre-warping: exact analog equivalence up to the warp of the
            // 43 kHz design; the two rates agree within 1.5 dB below 8 kHz, and lose the
            // 43 kHz warp above
            let tol = if hz > 8000.0 { 0.35 } else { 0.06 };
            assert!((a / b - 1.0).abs() < tol, "{hz} Hz: {a} vs {b}");
        }
    }

    #[test]
    fn tone_value_zero_is_the_install_state_and_the_table_is_the_arm_literal_pool() {
        // arm_vox_tone.py on bank0_CODE (OS v1.66): G+0 = r1 / 2^23, G+1 = float [this + 0xDE8]
        assert_eq!(TONE_TARGETS[0], [1.0, 0.0]);
        assert_eq!(TONE_TARGETS[0], GAIN_TARGETS);
        let g1_fixed = [
            0x80_0000u32,
            0x80_0000,
            0x55_59EE,
            0x55_59EE,
            0x55_59EE,
            0x39_E775,
            0x26_85A9,
            0x1B_9E7B,
            0,
        ];
        let g2_bits = [
            0u32,
            0x3D29_C50B,
            0x3DA6_1595,
            0x3E2E_19A1,
            0x3E80_500D,
            0x3E80_500D,
            0x3E80_500D,
            0x3E80_500D,
            0x3EC0_6DB5,
        ];
        for v in 0..9 {
            assert_eq!(
                TONE_TARGETS[v][0],
                g1_fixed[v] as f32 / 8_388_608.0,
                "G+0 of {v}"
            );
            assert_eq!(TONE_TARGETS[v][1].to_bits(), g2_bits[v], "G+1 of {v}");
        }
    }

    #[test]
    fn the_tone_word_lifts_the_presence_band_through_the_dc_blocked_path() {
        let fw = FIRMWARE_FRAME_RATE_HZ as f32;
        let level = |tone: u8, hz: f64| {
            let mut o = VoxOutput::new(fw);
            o.set_tone(tone);
            for _ in 0..80_000 {
                o.process(0.0);
            }
            let n = fw as usize;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for i in 0..2 * n {
                let w = 2.0 * PI * hz * i as f64 / f64::from(fw);
                let y = f64::from(o.process(w.sin() as f32));
                if i >= n {
                    re += y * w.sin();
                    im += y * w.cos();
                }
            }
            re.hypot(im)
        };
        // settled targets: |H| = |g1 H3 + g2 H1|; at 3 kHz the two low-passes leave -20 dB or less
        let (flat, bright) = (level(0, 3000.0), level(4, 3000.0));
        assert!(bright > 5.0 * flat, "{bright} vs {flat}");
        // at 150 Hz the tone word only trades g1 for a little g2: within 3 dB
        let (lo0, lo4) = (level(0, 150.0), level(4, 150.0));
        assert!((lo4 / lo0).log10().abs() * 20.0 < 3.0, "{lo4} vs {lo0}");
        // value 8 drops the filtered path entirely (G+0 = 0)
        assert!(level(8, 3000.0) > level(4, 3000.0));
    }

    #[test]
    fn tone_values_above_eight_clamp_and_gains_glide_instead_of_stepping() {
        let mut o = VoxOutput::new(48_000.0);
        o.set_tone(200);
        assert_eq!(o.targets, TONE_TARGETS[8]);
        o.process(0.1);
        assert!(o.gains[0] < 1.0 && o.gains[0] > 0.99, "{}", o.gains[0]);
    }

    #[test]
    fn gains_settle_at_their_targets_and_stay_finite() {
        let mut o = VoxOutput::new(48_000.0);
        o.gains = [0.0, 1.0];
        for _ in 0..200_000 {
            assert!(o.process(0.1).is_finite());
        }
        assert!((o.gains[0] - 1.0).abs() < 1e-4 && o.gains[1].abs() < 1e-4);
    }

    #[test]
    fn silence_in_silence_out_and_the_state_goes_idle() {
        let mut o = VoxOutput::new(48_000.0);
        for _ in 0..100 {
            o.process(1.0);
        }
        assert!(!o.is_idle());
        for _ in 0..200_000 {
            o.process(0.0);
        }
        assert!(o.is_idle());
        assert_eq!(o.process(0.0), 0.0);
    }
}
