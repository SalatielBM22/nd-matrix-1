//! Unison on the firmware stage waves (opt-in `--synth-stage-unison`, OQ22,
//! `docs/research/synth-stage-unison.md`).
//!
//! The ARM writes Unison into the oscillator P block as two pending words: `a` (the weights of the
//! two output lanes, and the gain) and `b` (the detune of the lanes and of a second oscillator).
//! With `a = b = Unison` the captured rows (`data/synth-p-words.csv`) equal the words the LLE
//! holds after factory programs loaded (`fw_wave_words.rs`). A single-oscillator stage then plays
//! as up to two oscillators on two lanes; MULTI and SUPER read the same words as [`StageWords`].

use std::sync::OnceLock;

use super::p_stage_words::StageWords;
use super::p_words::{words_of_type, PWords};

const WORDS_CSV: &str = include_str!("../../../../docs/research/data/synth-p-words.csv");

/// The lanes and oscillators of a single-oscillator stage under one Unison setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnisonMix {
    /// Frequency ratio `[oscillator][lane]`: `P[-32 + 2 osc + lane]`.
    pub ratios: [[f32; 2]; 2],
    /// Weight of a lane's own signal at its output `[oscillator][lane]`: `P[-16 + 4 osc + lane]`.
    pub own: [[f32; 2]; 2],
    /// Weight of the other lane's signal `[oscillator][lane]`: `P[-13 + 4 osc - lane]`.
    pub cross: [[f32; 2]; 2],
    /// `P[16]` of this setting over `P[16]` of Unison 0.
    pub gain: f32,
}

impl UnisonMix {
    fn from_words(w: &PWords, base_gain: f32) -> UnisonMix {
        let at = |i: i32, idle: f32| w.get(i).unwrap_or(idle);
        let mut m = UnisonMix {
            ratios: [[1.0; 2]; 2],
            own: [[0.0; 2]; 2],
            cross: [[0.0; 2]; 2],
            gain: w.gain() / base_gain,
        };
        for osc in 0..2 {
            for lane in 0..2 {
                let (o, l) = (osc as i32, lane as i32);
                m.ratios[osc][lane] = at(-32 + 2 * o + l, 1.0);
                m.own[osc][lane] = at(-16 + 4 * o + l, 0.0);
                m.cross[osc][lane] = at(-13 + 4 * o - l, 0.0);
            }
        }
        m
    }

    /// True when the second oscillator reaches an output.
    pub fn second_oscillator(&self) -> bool {
        self.own[1] != [0.0; 2] || self.cross[1] != [0.0; 2]
    }

    /// Left (lane x) and right (lane y) of the lane signals `s[2 osc + lane]`.
    pub fn mix(&self, s: [f32; 4]) -> (f32, f32) {
        let lane = |i: usize| {
            (0..2)
                .map(|o| self.own[o][i] * s[2 * o + i] + self.cross[o][i] * s[2 * o + 1 - i])
                .sum::<f32>()
                * self.gain
        };
        (lane(0), lane(1))
    }
}

/// The words of a stage type under Unison 0..=3.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageUnison {
    /// Lane mix of the single-oscillator stages.
    pub mix: [UnisonMix; 4],
    /// Words of the MULTI and SUPER stages.
    pub words: [StageWords; 4],
}

/// The base rows of a type with the `a = unison` and `b = unison` rows laid over them.
fn words_under(t: usize, unison: u8) -> Option<PWords> {
    let mut w = words_of_type(t)?.clone();
    if unison > 0 {
        let (a, b) = (format!("{t},{unison},0,"), format!("{t},0,{unison},"));
        for line in WORDS_CSV.lines() {
            if !(line.starts_with(&a) || line.starts_with(&b)) {
                continue;
            }
            let f: Vec<&str> = line.split(',').collect();
            let index = f.get(4).and_then(|v| v.parse().ok());
            let bits = f
                .get(5)
                .and_then(|v| v.strip_prefix("0x"))
                .and_then(|h| u32::from_str_radix(h, 16).ok());
            if let (Some(i), Some(bits)) = (index, bits) {
                w.set(i, bits);
            }
        }
    }
    Some(w)
}

fn build(t: usize) -> Option<StageUnison> {
    let all = [
        words_under(t, 0)?,
        words_under(t, 1)?,
        words_under(t, 2)?,
        words_under(t, 3)?,
    ];
    let base = all[0].gain();
    if base <= 0.0 {
        return None;
    }
    Some(StageUnison {
        mix: std::array::from_fn(|u| UnisonMix::from_words(&all[u], base)),
        words: std::array::from_fn(|u| StageWords::from_words(&all[u])),
    })
}

/// The Unison words of a stage type. The table is parsed on first use: call it at program load,
/// not from the audio thread.
pub fn stage_unison(t: usize) -> Option<StageUnison> {
    static T: OnceLock<Vec<Option<StageUnison>>> = OnceLock::new();
    T.get_or_init(|| (0..super::p_words::type_count()).map(build).collect())
        .get(t)
        .copied()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::super::fw_wave_words::WaveWords;
    use super::super::p_words::type_of;
    use super::*;

    #[test]
    fn the_saw_mix_equals_the_words_the_lle_holds() {
        // the wave stage writer is the same ARM unison writer (`wave-lle-p-words.md`)
        let saw = stage_unison(type_of(0, 2).unwrap()).unwrap();
        for u in 0..4u8 {
            let (m, lle) = (saw.mix[usize::from(u)], WaveWords::for_unison(u));
            assert_eq!(m.ratios, lle.ratios, "ratios at {u}");
            assert_eq!([m.own[0][0], m.own[1][0]], lle.own, "own at {u}");
            assert_eq!([m.cross[0][0], m.cross[1][0]], lle.cross, "cross at {u}");
            assert!((m.gain - lle.gain / 0.25).abs() < 1e-6, "gain at {u}");
        }
    }

    #[test]
    fn unison_zero_is_one_oscillator_and_two_or_more_add_the_second() {
        let saw = stage_unison(type_of(0, 2).unwrap()).unwrap();
        assert_eq!(saw.mix[0].mix([0.5, 0.5, 0.9, 0.9]), (0.5, 0.5));
        assert!(!saw.mix[1].second_oscillator());
        assert!(saw.mix[2].second_oscillator() && saw.mix[3].second_oscillator());
        // lane y reaches the left output through the cross weight
        assert!(saw.mix[1].mix([0.0, 1.0, 0.0, 0.0]).0 > 0.3);
    }

    #[test]
    fn multi_and_super_take_their_own_rows() {
        let multi = stage_unison(type_of(5, 0).unwrap()).unwrap();
        assert!(multi.words[3].ratios[0][0] > multi.words[0].ratios[0][0]);
        let sup = stage_unison(type_of(6, 2).unwrap()).unwrap();
        assert_ne!(sup.words[3].own, sup.words[0].own);
        assert_eq!(sup.words[3].ratios, sup.words[0].ratios);
    }

    #[test]
    fn the_unison_knob_changes_a_stage_wave_only_with_the_flag() {
        let render = |flag, unison| {
            let mut s = crate::synth::SynthLayer::new(48_000.0);
            s.chain = crate::synth::SynthChain::FirmwareStrip;
            s.osc_mode = crate::synth::SynthOscMode::Analog;
            s.strip_stage = crate::synth::FwStage::from_category_wave(3, 2); // Shape Square
            s.stage_unison_words = stage_unison(type_of(3, 2).unwrap());
            s.stage_unison = flag;
            s.unison = unison;
            s.note_on(60, 100);
            (0..24_000).map(|_| s.render_frame()).collect::<Vec<_>>()
        };
        assert_eq!(render(false, 0), render(false, 3));
        assert_eq!(render(true, 0), render(false, 0));
        assert_ne!(render(true, 3), render(false, 3));
    }

    #[test]
    fn multi_and_super_without_p_words_ignore_the_unison_knob() {
        use crate::synth::{FwStage, SynthChain, SynthLayer, SynthOscMode};
        for (category, wave, stage) in [(5, 0, FwStage::Multi), (6, 2, FwStage::Super24)] {
            let render = |unison| {
                let mut s = SynthLayer::new(48_000.0);
                s.chain = SynthChain::FirmwareStrip;
                s.osc_mode = SynthOscMode::Analog;
                s.strip_stage = Some(stage);
                s.p_table = None;
                s.stage_unison_words = stage_unison(type_of(category, wave).unwrap());
                s.stage_unison = true;
                s.unison = unison;
                s.note_on(60, 100);
                (0..4_000).map(|_| s.render_frame()).collect::<Vec<_>>()
            };
            assert_eq!(render(0), render(3), "{stage:?}");
        }
    }
}
