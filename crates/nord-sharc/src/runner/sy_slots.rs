//! Opt-in multi-slot tap of the SY1SY2 output frame (bean `ns4-ciwx`).
//!
//! A sample voice adds its stereo output at word `rec+0x33` of the frame buffer
//! (`DM(0x93590)`, default `0x932CA`): `frame[M4] += gain * sum(12 taps)`
//! (`docs/research/sy-smp-audio.md`). The ARM sets that word to **two words per synth layer**:
//! 0 for layer A, 2 for layer B, 4 for layer C. The default tap reads only words 0 and 1
//! (layer A), so a program whose sample sits on layer B or C leaves the ring at 0
//! (`docs/research/sample-sy-slots.md`). With [`SyModel::sy_slots`](super::live_sy::SyModel)
//! above 1 the tap sums that many stereo pairs instead. Default 1: the old tap.
use crate::core::Core;

/// Most stereo pairs the tap may sum (layers A, B, C of a scene, plus headroom).
pub const MAX_SLOTS: u32 = 8;

/// Float sum of `slots` stereo pairs starting at `at` (`[L, R]` as float bits).
///
/// With one slot the words are returned unchanged (bit exact with the default tap).
pub fn tap_pairs(core: &mut Core, at: u32, slots: u32) -> [u32; 2] {
    let mut word = |a: u32| core.dm_read(a).unwrap_or(0);
    if slots <= 1 {
        return [word(at), word(at + 1)];
    }
    let (mut l, mut r) = (0.0f32, 0.0f32);
    for k in 0..slots.min(MAX_SLOTS) {
        l += f32::from_bits(word(at + 2 * k));
        r += f32::from_bits(word(at + 2 * k + 1));
    }
    [l.to_bits(), r.to_bits()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn core_with(words: &[(u32, f32)]) -> Core {
        let mut c = Core::new(&vec![0u8; 0x24_0000]);
        for &(a, v) in words {
            c.dm_write(a, v.to_bits()).unwrap();
        }
        c
    }

    #[test]
    fn one_slot_returns_the_words_of_the_default_tap() {
        let mut c = core_with(&[(0x9_32CA, 0.25), (0x9_32CB, -0.5), (0x9_32CC, 0.75)]);
        assert_eq!(
            tap_pairs(&mut c, 0x9_32CA, 1),
            [0.25f32.to_bits(), (-0.5f32).to_bits()]
        );
    }

    #[test]
    fn a_layer_b_voice_is_invisible_to_one_slot_and_seen_by_three() {
        // a voice of layer B writes words 2 and 3
        let mut c = core_with(&[(0x9_32CC, 0.5), (0x9_32CD, 0.5)]);
        let one = tap_pairs(&mut c, 0x9_32CA, 1);
        assert_eq!(f32::from_bits(one[0]), 0.0);
        let three = tap_pairs(&mut c, 0x9_32CA, 3);
        assert_eq!(f32::from_bits(three[0]), 0.5);
        assert_eq!(f32::from_bits(three[1]), 0.5);
    }

    #[test]
    fn the_layers_are_summed_and_the_count_is_capped() {
        let mut c = core_with(&[(0x9_32CA, 0.25), (0x9_32CC, 0.25), (0x9_32CE, 0.5)]);
        assert_eq!(f32::from_bits(tap_pairs(&mut c, 0x9_32CA, 3)[0]), 1.0);
        let wide = tap_pairs(&mut c, 0x9_32CA, 1000);
        assert_eq!(
            f32::from_bits(wide[0]),
            1.0,
            "capped at MAX_SLOTS, no overrun"
        );
    }
}
