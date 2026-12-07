//! The four weighted sums of the ring (section 1 of the processor), sparse and exact.
//!
//! Equations (derived from the oracle's dataflow, `docs/research/organ-farfisa-bass.md` s22).
//! Sum `k` has `N_k` pairs; pair `q` multiplies the ring words `off_k + 2q + lane` by the weight
//! words `base_k + 2q + lane`, each PE on its own word. With `p_q` the product of pair `q`:
//!
//! | Quantity | Definition (a chain is a left to right sum starting at +0) |
//! |---|---|
//! | `ev` | chain of `p_q` for even `q <= N - 3` |
//! | `od` | chain of `p_q` for odd `q <= N - 2` |
//! | sums 0 to 2 | `(od + ev) + p_{N-1}` |
//! | sum 3 | `(ev + p_{N-1}) + od` |
//!
//! A pair with a zero weight (or a zero ring word) adds a zero: `x + (+-0) = x` for every `x`,
//! and a chain that starts at `+0` can never be `-0`, so such pairs are skipped without changing
//! one bit (VERIFIED: `skipping_zero_weights_equals_the_dense_chains` against dense chains of
//! the same equations, and the oracle tests). Only the held keys have weights, so the 188 pairs
//! per frame shrink to a handful.

use super::lane::{add, mul, F};

/// Pairs in sum 0 to 3. VERIFIED: loop counts 20, 23, 23, 22 of the routine give `2 L + 3` pairs;
/// `43 + 49 + 49 + 47 = 188` pairs are the `0x178` weight words of the record (research s4.1);
/// the dense equals the oracle's expression trees (`sums_match_the_oracle_trees`, s22).
pub(super) const PAIRS: [usize; 4] = [43, 49, 49, 47];
/// First weight word of each sum (in the 376 word record).
pub(super) const WBASE: [usize; 4] = [0, 86, 184, 282];
/// First ring word of each sum. Sum 3 starts 4 words in, and in frame 1 as well (VERIFIED: the
/// window is an absolute address in the routine, so sum 3 of frame 1 reads the ring of frame 0).
pub(super) const RBASE: [usize; 4] = [0, 0, 0, 4];
/// Weight words of a record.
pub(super) const WORDS: usize = 376;
/// Ring words per frame.
pub(super) const RING: usize = 98;

/// Weights of one record and the pairs that are not zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::organ::farfisa_fw) struct Weights {
    /// The 376 weight words as 40 bit floats.
    w: Box<[F; WORDS]>,
    /// Per sum and lane: the pairs `q` with a non zero weight, ascending.
    nz: [[([u8; 49], usize); 2]; 4],
}

impl Weights {
    pub(super) fn new() -> Self {
        Self {
            w: vec![0; WORDS]
                .into_boxed_slice()
                .try_into()
                .expect("weight length"),
            nz: [[([0; 49], 0); 2]; 4],
        }
    }

    /// Sets weight word `i` (0..376) from a 32 bit float word and rebuilds the pair lists.
    pub(super) fn set_word(&mut self, i: usize, word: u32) {
        self.w[i] = u64::from(word) << 8;
        self.rebuild();
    }

    /// Sets weight word `i` without rebuilding the lists (call [`Self::rebuild`] after a run).
    pub(super) fn set_word_lazy(&mut self, i: usize, word: u32) {
        self.w[i] = u64::from(word) << 8;
    }

    /// The weight word `i` as stored (`word << 8`).
    #[cfg(test)]
    pub(super) fn word(&self, i: usize) -> u32 {
        (self.w[i] >> 8) as u32
    }

    pub(super) fn rebuild(&mut self) {
        for k in 0..4 {
            for lane in 0..2 {
                let mut n = 0;
                let list = &mut self.nz[k][lane].0;
                for q in 0..PAIRS[k] {
                    // a float with a zero exponent is a zero, whatever its fraction
                    if (self.w[WBASE[k] + 2 * q + lane] >> 31) & 0xFF != 0 {
                        list[n] = q as u8;
                        n += 1;
                    }
                }
                self.nz[k][lane].1 = n;
            }
        }
    }

    /// Sum `k` of both lanes for `ring` (one frame, 98 words as 40 bit floats; `ring3` for sum 3).
    pub(super) fn sum(&self, k: usize, ring: &[F; RING], ring3: &[F; RING]) -> [F; 2] {
        let src = if k == 3 { ring3 } else { ring };
        let n = PAIRS[k];
        let mut out = [0; 2];
        for (lane, o) in out.iter_mut().enumerate() {
            let (list, count) = &self.nz[k][lane];
            let (mut ev, mut od, mut last) = (0, 0, 0);
            for &q in &list[..*count] {
                let q = usize::from(q);
                let p = mul(
                    src[RBASE[k] + 2 * q + lane],
                    self.w[WBASE[k] + 2 * q + lane],
                );
                if q == n - 1 {
                    last = p;
                } else if q % 2 == 0 {
                    ev = add(ev, p);
                } else {
                    od = add(od, p);
                }
            }
            *o = if k < 3 {
                add(add(od, ev), last)
            } else {
                add(add(ev, last), od)
            };
        }
        out
    }

    /// The same sum with every pair, no skipping (the definition; test oracle of [`Self::sum`]).
    #[cfg(test)]
    pub(super) fn sum_dense(&self, k: usize, ring: &[F; RING], ring3: &[F; RING]) -> [F; 2] {
        let src = if k == 3 { ring3 } else { ring };
        let n = PAIRS[k];
        let mut out = [0; 2];
        for (lane, o) in out.iter_mut().enumerate() {
            let (mut ev, mut od, mut last) = (0, 0, 0);
            for q in 0..n {
                let p = mul(
                    src[RBASE[k] + 2 * q + lane],
                    self.w[WBASE[k] + 2 * q + lane],
                );
                if q == n - 1 {
                    last = p;
                } else if q % 2 == 0 {
                    ev = add(ev, p);
                } else {
                    od = add(od, p);
                }
            }
            *o = if k < 3 {
                add(add(od, ev), last)
            } else {
                add(add(ev, last), od)
            };
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xorshift(s: &mut u32) -> u32 {
        *s ^= *s << 13;
        *s ^= *s >> 17;
        *s ^= *s << 5;
        *s
    }

    /// A random float word of moderate size (sign, exponent 120..135).
    fn word(s: &mut u32) -> u32 {
        (xorshift(s) & 0x807F_FFFF) | ((120 + xorshift(s) % 16) << 23)
    }

    #[test]
    fn skipping_zero_weights_equals_the_dense_chains() {
        let mut s = 0x1234_5678;
        for round in 0..200 {
            let mut w = Weights::new();
            // a few held "keys": non zero weights, some with the sign set, a few zero-ring cases
            for _ in 0..(1 + round % 9) {
                let i = (xorshift(&mut s) as usize) % WORDS;
                w.set_word(i, word(&mut s));
            }
            let mut ring = [0u64; RING];
            let mut ring3 = [0u64; RING];
            for k in 0..RING {
                let z = xorshift(&mut s).is_multiple_of(7);
                ring[k] = if z { 0 } else { u64::from(word(&mut s)) << 8 };
                ring3[k] = u64::from(word(&mut s)) << 8;
            }
            for k in 0..4 {
                assert_eq!(
                    w.sum(k, &ring, &ring3),
                    w.sum_dense(k, &ring, &ring3),
                    "round {round} sum {k}"
                );
            }
        }
    }

    #[test]
    fn a_denormal_weight_is_a_zero_and_sum_3_reads_its_own_ring() {
        let mut w = Weights::new();
        w.set_word(5, 0x0000_1234); // exponent 0: skipped
        w.set_word(282, 0x3F80_0000); // sum 3, pair 0, lane 0
        let one = 0x3F80_0000u64 << 8;
        let (mut ring, mut ring3) = ([0u64; RING], [0u64; RING]);
        ring[4] = one; // sum 3 must not read this
        ring3[4] = 0x4000_0000u64 << 8;
        assert_eq!(w.sum(0, &ring, &ring3), [0, 0]);
        assert_eq!(w.sum(3, &ring, &ring3), [0x4000_0000u64 << 8, 0]);
        assert_eq!(w.word(282), 0x3F80_0000);
    }
}
