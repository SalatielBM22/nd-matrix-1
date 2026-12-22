//! The Farfisa processor `0x122B85` as hand written Rust equations (exact, sparse).
//!
//! The routine is a fixed dataflow of 40 bit float adds, subtracts and multiplies. This module
//! writes that dataflow down as equations (`docs/research/organ-farfisa-bass.md` s22), section by
//! section, with the 40 bit rounding of [`crate::organ::b3_bass_fw::f40`]:
//!
//! | Section | File | Content |
//! |---|---|---|
//! | 1 | [`sums`] | four weighted sums of the ring, only the non zero weights |
//! | 2 to 4 | [`mix`] | bias, gains, 3 x 2 matrix, two high pass sections, output gain, two ladders |
//! | 5 to 6 | [`chains`] | lattice chains (table chosen by a flag word), last ladder, output stage |
//!
//! Every number of the filters is read from the DM window of the user's own image at setup
//! ([`FarfisaNative::from_machine`]); the layout of the record is checked there and a different
//! layout gives `None`, so the stage then keeps the interpreter. VERIFIED bit identical against
//! the compiled interpreter (`farfisa_fw::tests`): every DM word of the window and both output
//! words after every call, for many key sets, tabs and both lattice tables.
//!
//! Real-time safety: `step` does not allocate, lock or do I/O.

mod chains;
mod lane;
mod mix;
mod sums;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_sections;

use super::{RING, RING_LEN};
use crate::organ::b3_bass_fw::Machine;
use chains::{chains, last_ladder, output};
use lane::{add, Win, BASE, F, LEN};
use mix::{ladders, mix};
use sums::Weights;

/// First weight word of the record. VERIFIED: `DM 0x95FFC`, research s4.1 (the key-down words
/// land at `0x95FE4 + key + {0, 0x62, 0xD0}`).
const WEIGHT_BASE: u32 = 0x9_5FFC;
/// The lattice selection word (`0xC2C2C`): a non zero exponent selects table 1. VERIFIED: the
/// jump condition of the routine (`AZ` of `PASS` of this word, research s16), both tables by
/// `native_equals_the_interpreter_on_random_keys_tabs_and_tables`.
const FLAG_WORD: u32 = 0xC_2C2C;
/// The record the routine reads its pointers from, and the values it must hold for these
/// equations to apply (VERIFIED: image words, research s4.1 and the oracle trace).
const LAYOUT: [(u32, u32); 12] = [
    (0xB_472C, 0xC_2D78),
    (0xB_472D, 0xC_2C40),
    (0xB_472E, 0x9_5FFC),
    (0xB_472F, 0x9_65FC),
    (0x9_65DC, 0xC_2CD8),
    (0x9_65DD, 0xC_2920),
    (0x9_65DE, 0xC_27E8),
    (0x9_65DF, 0xC_2860),
    (0x9_65E0, 0xC_2810),
    (0x9_65E1, 0xC_2870),
    (0x9_65E2, 0xC_2842),
    (0x9_65E3, 0xC_2884),
];

/// The native processor: DM window, weights, the two ring frames and the output words.
#[derive(Debug, Clone)]
pub(super) struct FarfisaNative {
    win: Win,
    weights: Weights,
    ring: [[F; RING_LEN]; 2],
    out: [u32; 4],
}

impl FarfisaNative {
    /// Takes the window and the weights of `m` (setup time); `None` when the record does not have
    /// the layout these equations were derived for.
    pub(super) fn from_machine(m: &Machine) -> Option<Self> {
        if m.m[2] != 2 || m.m[10] != 2 {
            return None;
        }
        Self::from_reader(&|a| m.rd(a))
    }

    /// [`Self::from_machine`] on any DM reader (the synthetic fixtures of the tests).
    pub(super) fn from_reader(rd: &dyn Fn(u32) -> u32) -> Option<Self> {
        if LAYOUT.iter().any(|&(a, v)| rd(a) != v) {
            return None;
        }
        let mut win = Win::zeroed();
        for k in 0..LEN as u32 {
            win.set_word(BASE + k, rd(BASE + k));
        }
        let mut weights = Weights::new();
        for k in 0..sums::WORDS as u32 {
            weights.set_word_lazy(k as usize, rd(WEIGHT_BASE + k));
        }
        weights.rebuild();
        Some(Self {
            win,
            weights,
            ring: [[0; RING_LEN]; 2],
            out: [0; 4],
        })
    }

    /// Writes a DM word: a weight word or a word of the window; others are ignored.
    pub(super) fn set_word(&mut self, a: u32, w: u32) {
        if (WEIGHT_BASE..WEIGHT_BASE + sums::WORDS as u32).contains(&a) {
            self.weights.set_word((a - WEIGHT_BASE) as usize, w);
        } else if (BASE..BASE + LEN as u32).contains(&a) {
            self.win.set_word(a, w);
        }
    }

    /// One ring frame (`frame` 0 or 1) of 98 float words.
    pub(super) fn set_ring(&mut self, frame: usize, ring: &[f32; RING_LEN]) {
        for (d, s) in self.ring[frame].iter_mut().zip(ring) {
            *d = u64::from(s.to_bits()) << 8;
        }
    }

    /// Both ring frames from the 196 raw words of `DM 0xC2B52..` (golden tests).
    #[cfg(test)]
    pub(super) fn set_ring_words(&mut self, words: &[u32]) {
        for (k, &w) in words.iter().enumerate().take(2 * RING_LEN) {
            self.ring[k / RING_LEN][k % RING_LEN] = u64::from(w) << 8;
        }
    }

    /// The window with the ring and the output words written in, as the machine's DM shows them.
    #[cfg(test)]
    pub(super) fn window_like_machine(&self) -> Win {
        let mut w = self.win.clone();
        for (&base, ring) in RING.iter().zip(&self.ring) {
            for (k, v) in ring.iter().enumerate() {
                w.set_word(base + k as u32, (v >> 8) as u32);
            }
        }
        w
    }

    /// The four output words `DM 0xC4000..0xC4003`.
    #[cfg(test)]
    pub(super) fn out_words(&self) -> [u32; 4] {
        self.out
    }

    /// The weights (tests).
    #[cfg(test)]
    pub(super) fn weights(&self) -> &Weights {
        &self.weights
    }

    /// One frame: sums, mixing, ladders, chains, output pair.
    fn frame(&mut self, f: usize) -> [F; 2] {
        let (ring, ring0) = (&self.ring[f], &self.ring[0]);
        let s = [
            self.weights.sum(0, ring, ring0),
            self.weights.sum(1, ring, ring0),
            self.weights.sum(2, ring, ring0),
            self.weights.sum(3, ring, ring0),
        ];
        let u = [add(s[0][0], s[0][1]), add(s[1][0], s[1][1])];
        let v = [add(s[2][0], s[2][1]), add(s[3][0], s[3][1])];
        let flag = (self.win.word(FLAG_WORD) >> 23) & 0xFF != 0;
        let w = &mut self.win;
        let mixed = mix(w, u, v);
        ladders(w, &mixed);
        chains(w, mixed.o, flag);
        last_ladder(w);
        output(w)
    }

    /// One processor call (two frames): the output samples of lane PEx of both frames.
    pub(super) fn step(&mut self) -> [f32; 2] {
        self.step_frames(2)
    }

    /// `step` for the first `n` frames only (a test hook: the oracle's loop count can be cut).
    pub(super) fn step_frames(&mut self, n: usize) -> [f32; 2] {
        for f in 0..n {
            let o = self.frame(f);
            self.out[2 * f] = (o[0] >> 8) as u32;
            self.out[2 * f + 1] = (o[1] >> 8) as u32;
            let next = if f == 0 { RING[1] } else { RING[1] + 0x62 };
            self.win.set_word(0xC_2C16, next);
            self.win.set_word(0xC_2C17, next);
        }
        self.win.set_word(0xC_2C18, WEIGHT_BASE);
        self.win.set_word(0xC_2C19, WEIGHT_BASE);
        [f32::from_bits(self.out[0]), f32::from_bits(self.out[2])]
    }
}

#[cfg(test)]
mod tests_mod {
    use super::*;

    #[test]
    fn an_image_without_the_layout_gets_no_native_processor() {
        assert!(FarfisaNative::from_reader(&|_| 0).is_none());
    }

    #[test]
    fn a_native_processor_on_a_layout_image_is_silent_without_input() {
        let rd = |a: u32| LAYOUT.iter().find(|&&(x, _)| x == a).map_or(0, |&(_, v)| v);
        let mut n = FarfisaNative::from_reader(&rd).expect("layout accepted");
        assert_eq!(n.step(), [0.0, 0.0]);
        assert_eq!(n.out_words(), [0; 4]);
    }
}
