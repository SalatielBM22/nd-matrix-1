//! Opt-in tap of the synth voice channel records of PNO core 2 / ORG core 2 (`VoiceTap`).
//!
//! The synth voice (oscillator stage A, filter stage B) ends in the channel records
//! `DM(0xC1F89 + 0x36 c)`, `c = 0..7`, not in an audio lane: the recall and key streams of the real
//! ARM install no mix or output stage that moves it to `DM(0xB0000..0xB2FFF)` (16 words change
//! there, all constants; `docs/research/synth-e2e-oracle-vs-native.md` s4,
//! `docs/research/lle-synth-voice-path.md`). So a synth program is digital silence on the bus
//! although the voice runs. This tap is the stand-in for the missing mix: after every pass it adds
//! the channels that moved to the node's output frames (default off).
//!
//! * `VERIFIED`: record base `0xC1F96 + 0x36 c` with the stage output 13 words before it (4
//!   samples per pass at stage rate 86,804.69 Hz, every sample in an L/R pair), `synth-e2e-oracle`
//!   s1 and `org-stage-map` s2, `sharc-sys --tap 0xC1F89:8`.
//! * `ASSUMED`: 2:1 decimation by averaging sample pairs (stage rate = twice the 43,402.34 Hz bus
//!   frame rate, no anti-alias filter), unity gain (the layer gain, pan and mix the ARM sets are
//!   not in this path), and that a record which did not change since the last pass belongs to an
//!   idle channel (a freed voice keeps its last words).

use super::audio_bus::Frame;
use crate::core::Core;

/// First stage output word of channel 0. VERIFIED, see the module note.
pub const VOICE_BASE: u32 = 0xC_1F89;
/// Words between channel records (`0x36`). VERIFIED, see the module note.
pub const VOICE_STRIDE: u32 = 0x36;
/// Channels of the stage (4 slots, x and y of the SIMD pair). VERIFIED (`org-stage-map` s2).
pub const VOICE_CHANNELS: usize = 8;
/// Words read per channel: 4 samples, each an L/R pair.
/// EMPIRICAL: `docs/research/synth-e2e-oracle-vs-native.md` s4 (4 samples per pass at the stage
/// rate, each an L/R pair); checked by a dump of the moved records of `noarpA` (12,000 ticks),
/// where the 8-word windows changed as one unit (`lle-synth-voice-path.md`). The stage code was
/// not re-disassembled for this constant.
const WORDS: usize = 8;

/// The tap and its memory of the previous pass.
#[derive(Clone, Debug)]
pub struct VoiceTap {
    prev: [[u32; WORDS]; VOICE_CHANNELS],
}

impl Default for VoiceTap {
    fn default() -> Self {
        Self {
            prev: [[0; WORDS]; VOICE_CHANNELS],
        }
    }
}

impl VoiceTap {
    /// The two frames the moved channels add this pass (`[0.0; 2]` frames when none moved).
    pub fn read(&mut self, core: &mut Core) -> [Frame; 2] {
        let mut out = [[0.0f32; 2]; 2];
        for (c, prev) in self.prev.iter_mut().enumerate() {
            let base = VOICE_BASE + VOICE_STRIDE * c as u32;
            let mut w = [0u32; WORDS];
            for (k, x) in w.iter_mut().enumerate() {
                *x = core.dm_read(base + k as u32).unwrap_or(0);
            }
            let moved = w != *prev && w.iter().any(|&x| x != 0);
            *prev = w;
            if !moved {
                continue;
            }
            let f = |i: usize| {
                let v = f32::from_bits(w[i]);
                if v.is_finite() {
                    v
                } else {
                    0.0
                }
            };
            for (n, frame) in out.iter_mut().enumerate() {
                let (a, b) = (4 * n, 4 * n + 2);
                frame[0] += 0.5 * (f(a) + f(b));
                frame[1] += 0.5 * (f(a + 1) + f(b + 1));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;

    fn put(c: &mut Core, ch: u32, words: [f32; WORDS]) {
        for (k, w) in words.iter().enumerate() {
            c.dm_write(VOICE_BASE + VOICE_STRIDE * ch + k as u32, w.to_bits())
                .unwrap();
        }
    }

    #[test]
    fn a_moved_channel_adds_the_average_of_each_sample_pair() {
        let mut c = core_with(&[0x0000]);
        let mut t = VoiceTap::default();
        put(&mut c, 0, [1.0, 1.0, 3.0, 3.0, -2.0, -2.0, 0.0, 0.0]);
        assert_eq!(t.read(&mut c), [[2.0, 2.0], [-1.0, -1.0]]);
    }

    #[test]
    fn a_record_that_did_not_move_is_idle_and_adds_nothing() {
        let mut c = core_with(&[0x0000]);
        let mut t = VoiceTap::default();
        put(&mut c, 0, [1.0; WORDS]);
        assert_eq!(t.read(&mut c)[0], [1.0, 1.0]);
        assert_eq!(t.read(&mut c), [[0.0; 2]; 2], "same words again: idle");
        put(&mut c, 0, [0.5; WORDS]);
        assert_eq!(t.read(&mut c)[0], [0.5, 0.5]);
    }

    #[test]
    fn channels_add_and_a_non_finite_word_counts_as_silence() {
        let mut c = core_with(&[0x0000]);
        let mut t = VoiceTap::default();
        put(&mut c, 0, [1.0; WORDS]);
        put(&mut c, 3, [2.0; WORDS]);
        let mut bad = [4.0; WORDS];
        bad[0] = f32::NAN;
        put(&mut c, 7, bad);
        // channel 7: first pair (NaN -> 0, 4) averages 2.0 in L
        assert_eq!(t.read(&mut c)[0], [1.0 + 2.0 + 2.0, 1.0 + 2.0 + 4.0]);
    }

    #[test]
    fn the_record_geometry_matches_the_documented_addresses() {
        assert_eq!(VOICE_BASE + VOICE_STRIDE, 0xC1FBF);
        assert_eq!(VOICE_BASE + 7 * VOICE_STRIDE, 0xC2103);
    }
}
