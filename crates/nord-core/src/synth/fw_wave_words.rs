//! The P-block words the ARM leaves for a WAVETABLE layer in PNO core 2 (stage `0x1247B6`), by
//! the layer's Unison setting.
//!
//! The stage reads, per lane `i` (x = 0, y = 1) and oscillator `j` (0, 1): the ratio
//! `P[-32 + 2 j + i]`, the weight group `P[-16 + 4 j .. -13 + 4 j]` (own `w[i]`, cross `w[3 - i]`)
//! and the gain `P[16 + i]`; lane x plays `P[16] g Sum_j (own_j x_j + cross_j y_j)`
//! (`docs/research/synth-stage-models-13.md` s3, `tools/synth_stage_wave.py`).
//!
//! Source of the numbers: the words read from the PNO core 2 memory of the LLE (live ARM plus
//! SHARC, OS v1.66) after each factory program loaded, `the research note`
//! (`tools/wave_lle_words.py`, `docs/research/wave-lle-p-words.md`). Unison 0 is the type 54 row
//! (Broken Chip, 90s Organ, Dreamy Syn Tines, Calling Whl); unison 2 and 3 are the WAVETABLE
//! layers of Gravity Whl, Shiny Synth Keys and 70s CP Strings; unison 1 follows from the same
//! ARM unison writer on an ANALOG layer (Gravity Whl layer B, slot 2).

/// The words of one WAVETABLE layer, in the units of the stage listing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaveWords {
    /// `ratios[osc][lane]`: `P[-32 + 2 osc + lane]`.
    pub ratios: [[f32; 2]; 2],
    /// Weight of the own lane at the lane x output, per oscillator: `P[-16 + 4 osc]`.
    pub own: [f32; 2],
    /// Weight of the other lane at the lane x output, per oscillator: `P[-13 + 4 osc]`.
    pub cross: [f32; 2],
    /// Stage output gain `P[16]`.
    pub gain: f32,
}

const fn f(bits: u32) -> f32 {
    f32::from_bits(bits)
}

/// VERIFIED: the words per Unison setting 0..=3 (PNO core 2 after the program load, LLE).
/// Source `the research note` (Broken Chip / Gravity Whl layer B / Gravity
/// Whl / 70s CP Strings), checked by `the_words_equal_the_lle_capture_of_every_wave_layer`.
/// Unison 1 comes from an ANALOG layer (same writer, no WAVETABLE layer sets it in the factory
/// bank); unison 2 and 3 were read on WAVETABLE layers, unison 0 on seven.
pub const WAVE_WORDS: [WaveWords; 4] = [
    WaveWords {
        ratios: [[f(0x3F80_0000); 2]; 2],
        own: [f(0x3F80_0000), 0.0],
        cross: [0.0, 0.0],
        gain: f(0x3E80_0000),
    },
    WaveWords {
        ratios: [[f(0x3F80_25E1), f(0x3F7F_B44E)], [1.0, 1.0]],
        own: [f(0x3F6C_835E), 0.0],
        cross: [f(0x3EC3_EF15), 0.0],
        gain: f(0x3E80_0000),
    },
    WaveWords {
        ratios: [
            [f(0x3F80_4BCB), f(0x3F7F_68BE)],
            [f(0x3F7F_CDEE), f(0x3F80_193B)],
        ],
        own: [f(0x3F6C_835E), f(0x3F6C_835E)],
        cross: [f(0x3EC3_EF15), f(0x3EC3_EF15)],
        gain: f(0x3E35_04F3),
    },
    WaveWords {
        ratios: [
            [f(0x3F80_71C5), f(0x3F7F_1D3F)],
            [f(0x3F7F_B44E), f(0x3F80_25E1)],
        ],
        own: [f(0x3F6C_835E), f(0x3F6C_835E)],
        cross: [f(0x3EC3_EF15), f(0x3EC3_EF15)],
        gain: f(0x3E35_04F3),
    },
];

impl WaveWords {
    /// The words of the layer's Unison setting (`0..=3`, larger values clamp).
    pub fn for_unison(unison: u8) -> &'static WaveWords {
        &WAVE_WORDS[usize::from(unison.min(3))]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words read from PNO core 2 of the LLE after the program loaded (`tools/wave_lle_words.py`,
    /// `docs/research/wave-lle-p-words.md`): `(program, layer, unison, P index, bits)`, lane x words.
    const CAPTURE: &[(&str, &str, u8, i32, u32)] = &[
        ("Gravity Whl", "a", 2, -32, 0x3f804bcb),
        ("Gravity Whl", "a", 2, -31, 0x3f7f68be),
        ("Gravity Whl", "a", 2, -30, 0x3f7fcdee),
        ("Gravity Whl", "a", 2, -29, 0x3f80193b),
        ("Gravity Whl", "a", 2, -16, 0x3f6c835e),
        ("Gravity Whl", "a", 2, -13, 0x3ec3ef15),
        ("Gravity Whl", "a", 2, -12, 0x3f6c835e),
        ("Gravity Whl", "a", 2, -9, 0x3ec3ef15),
        ("Gravity Whl", "a", 2, 16, 0x3e3504f3),
        ("Gravity Whl", "a", 2, 17, 0x3e3504f3),
        ("Shiny Synth Keys", "a", 2, -32, 0x3f804bcb),
        ("Shiny Synth Keys", "a", 2, -31, 0x3f7f68be),
        ("Shiny Synth Keys", "a", 2, -30, 0x3f7fcdee),
        ("Shiny Synth Keys", "a", 2, -29, 0x3f80193b),
        ("Shiny Synth Keys", "a", 2, -16, 0x3f6c835e),
        ("Shiny Synth Keys", "a", 2, -13, 0x3ec3ef15),
        ("Shiny Synth Keys", "a", 2, -12, 0x3f6c835e),
        ("Shiny Synth Keys", "a", 2, -9, 0x3ec3ef15),
        ("Shiny Synth Keys", "a", 2, 16, 0x3e3504f3),
        ("Shiny Synth Keys", "a", 2, 17, 0x3e3504f3),
        ("90s Organ", "a", 0, -32, 0x3f800000),
        ("90s Organ", "a", 0, -31, 0x3f800000),
        ("90s Organ", "a", 0, -30, 0x3f800000),
        ("90s Organ", "a", 0, -29, 0x3f800000),
        ("90s Organ", "a", 0, -16, 0x3f800000),
        ("90s Organ", "a", 0, -13, 0x00000000),
        ("90s Organ", "a", 0, -12, 0x00000000),
        ("90s Organ", "a", 0, -9, 0x00000000),
        ("90s Organ", "a", 0, 16, 0x3e800000),
        ("90s Organ", "a", 0, 17, 0x3e800000),
        ("Broken Chip", "a", 0, -32, 0x3f800000),
        ("Broken Chip", "a", 0, -31, 0x3f800000),
        ("Broken Chip", "a", 0, -30, 0x3f800000),
        ("Broken Chip", "a", 0, -29, 0x3f800000),
        ("Broken Chip", "a", 0, -16, 0x3f800000),
        ("Broken Chip", "a", 0, -13, 0x00000000),
        ("Broken Chip", "a", 0, -12, 0x00000000),
        ("Broken Chip", "a", 0, -9, 0x00000000),
        ("Broken Chip", "a", 0, 16, 0x3e800000),
        ("Broken Chip", "a", 0, 17, 0x3e800000),
        ("Broken Chip", "b", 0, -32, 0x3f800000),
        ("Broken Chip", "b", 0, -31, 0x3f800000),
        ("Broken Chip", "b", 0, -30, 0x3f800000),
        ("Broken Chip", "b", 0, -29, 0x3f800000),
        ("Broken Chip", "b", 0, -16, 0x3f800000),
        ("Broken Chip", "b", 0, -13, 0x00000000),
        ("Broken Chip", "b", 0, -12, 0x00000000),
        ("Broken Chip", "b", 0, -9, 0x00000000),
        ("Broken Chip", "b", 0, 16, 0x3e800000),
        ("Broken Chip", "b", 0, 17, 0x3e800000),
        ("Broken Chip", "c", 0, -32, 0x3f800000),
        ("Broken Chip", "c", 0, -31, 0x3f800000),
        ("Broken Chip", "c", 0, -30, 0x3f800000),
        ("Broken Chip", "c", 0, -29, 0x3f800000),
        ("Broken Chip", "c", 0, -16, 0x3f800000),
        ("Broken Chip", "c", 0, -13, 0x00000000),
        ("Broken Chip", "c", 0, -12, 0x00000000),
        ("Broken Chip", "c", 0, -9, 0x00000000),
        ("Broken Chip", "c", 0, 16, 0x3e800000),
        ("Broken Chip", "c", 0, 17, 0x3e800000),
        ("Calling Whl", "a", 0, -32, 0x3f800000),
        ("Calling Whl", "a", 0, -31, 0x3f800000),
        ("Calling Whl", "a", 0, -30, 0x3f800000),
        ("Calling Whl", "a", 0, -29, 0x3f800000),
        ("Calling Whl", "a", 0, -16, 0x3f800000),
        ("Calling Whl", "a", 0, -13, 0x00000000),
        ("Calling Whl", "a", 0, -12, 0x00000000),
        ("Calling Whl", "a", 0, -9, 0x00000000),
        ("Calling Whl", "a", 0, 16, 0x3e800000),
        ("Calling Whl", "a", 0, 17, 0x3e800000),
        ("Dreamy Syn Tines", "a", 0, -32, 0x3f800000),
        ("Dreamy Syn Tines", "a", 0, -31, 0x3f800000),
        ("Dreamy Syn Tines", "a", 0, -30, 0x3f800000),
        ("Dreamy Syn Tines", "a", 0, -29, 0x3f800000),
        ("Dreamy Syn Tines", "a", 0, -16, 0x3f800000),
        ("Dreamy Syn Tines", "a", 0, -13, 0x00000000),
        ("Dreamy Syn Tines", "a", 0, -12, 0x00000000),
        ("Dreamy Syn Tines", "a", 0, -9, 0x00000000),
        ("Dreamy Syn Tines", "a", 0, 16, 0x3e800000),
        ("Dreamy Syn Tines", "a", 0, 17, 0x3e800000),
        ("70s CP Strings", "a", 3, -32, 0x3f8071c5),
        ("70s CP Strings", "a", 3, -31, 0x3f7f1d3f),
        ("70s CP Strings", "a", 3, -30, 0x3f7fb44e),
        ("70s CP Strings", "a", 3, -29, 0x3f8025e1),
        ("70s CP Strings", "a", 3, -16, 0x3f6c835e),
        ("70s CP Strings", "a", 3, -13, 0x3ec3ef15),
        ("70s CP Strings", "a", 3, -12, 0x3f6c835e),
        ("70s CP Strings", "a", 3, -9, 0x3ec3ef15),
        ("70s CP Strings", "a", 3, 16, 0x3e3504f3),
        ("70s CP Strings", "a", 3, 17, 0x3e3504f3),
    ];

    fn captured(program: &str, layer: &str) -> Vec<(i32, u32)> {
        CAPTURE
            .iter()
            .filter(|c| c.0 == program && c.1 == layer)
            .map(|c| (c.3, c.4))
            .collect()
    }

    fn check(program: &str, layer: &str, unison: u8) {
        let rows = captured(program, layer);
        assert!(!rows.is_empty(), "{program} {layer}");
        let w = WaveWords::for_unison(unison);
        for (i, bits) in rows {
            let got = match i {
                -32..=-29 => w.ratios[((i + 32) / 2) as usize][((i + 32) % 2) as usize],
                -16 | -12 => w.own[((i + 16) / 4) as usize],
                -13 | -9 => w.cross[((i + 13) / 4) as usize],
                // lane y words: only the lane x output is modelled
                -15 | -14 | -11 | -10 => continue,
                16 | 17 => w.gain,
                _ => panic!("unexpected index {i}"),
            };
            assert_eq!(got.to_bits(), bits, "{program} {layer} P[{i}]");
        }
    }

    #[test]
    fn the_words_equal_the_lle_capture_of_every_wave_layer() {
        for (p, l, u) in [
            ("Broken Chip", "a", 0),
            ("Broken Chip", "b", 0),
            ("Broken Chip", "c", 0),
            ("90s Organ", "a", 0),
            ("Dreamy Syn Tines", "a", 0),
            ("Calling Whl", "a", 0),
            ("Gravity Whl", "a", 2),
            ("Shiny Synth Keys", "a", 2),
            ("70s CP Strings", "a", 3),
        ] {
            check(p, l, u);
        }
    }

    #[test]
    fn the_unison_words_follow_the_arm_writer_ladder() {
        let c = |a: f32, b: f32| (a - b).abs() < 1e-6;
        let (u0, u1, u2, u3) = (
            &WAVE_WORDS[0],
            &WAVE_WORDS[1],
            &WAVE_WORDS[2],
            &WAVE_WORDS[3],
        );
        // one oscillator at weight 1 and P[16] = 0.25 without unison (not 0.5 + 0.5)
        assert!(c(u0.own[0], 1.0) && u0.own[1] == 0.0 && c(u0.gain, 0.25));
        // detune pairs 2 / 4 / 6 cents on oscillator 1: 2^(+-c / 1200)
        for (u, cents) in [(u1, 2.0f32), (u2, 4.0), (u3, 6.0)] {
            let r = (cents / 1200.0).exp2();
            assert!(
                c(u.ratios[0][0], r) && c(u.ratios[0][1], 1.0 / r),
                "{cents}"
            );
        }
        // the lane rotation cos / sin of pi / 8, a second oscillator from unison 2, gain 0.25 / sqrt 2
        assert!(c(u1.own[0], (std::f32::consts::FRAC_PI_8).cos()) && u1.own[1] == 0.0);
        assert!(c(u2.cross[1], (std::f32::consts::FRAC_PI_8).sin()));
        assert!(c(u2.gain, 0.25 * std::f32::consts::FRAC_1_SQRT_2) && c(u1.gain, 0.25));
    }

    #[test]
    fn a_larger_unison_clamps_to_three() {
        assert_eq!(WaveWords::for_unison(9), &WAVE_WORDS[3]);
    }
}
