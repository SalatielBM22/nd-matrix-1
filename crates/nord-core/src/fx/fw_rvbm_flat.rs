//! The wrapper `0x120FDB` of the multi-tap reverb as a flat kernel on the two channels (#691).
//!
//! The generated port (`fw_rvbm_steps_wrap.rs`, now the test reference) spends about half of a
//! reverb call interpreting 201 instructions that are three biquads, the core call, three more
//! biquads and a mix: no branch and no address depends on the signal. This file is the same
//! arithmetic, in the same order, on plain arrays: both channels of a frame advance together, as
//! the two processing elements of the DSP do. No SIMD intrinsics, no allocation.
//!
//! The words the routine stores are identical to the generated port, so the core, the idle skip
//! and the next call see the same memory (tests below, and the oracle goldens). Scratch registers
//! and address registers that nothing reads are not written; the core only takes `R12`, `R14`,
//! `I1` and `M9` from its caller.
//!
//! VERIFIED: `tests` compare every memory word with the generated port; the oracle checks are
//! `tests_fw_rvbm_golden.rs`.

use super::fw_ext40::Fp;
use super::fw_leslie_core::{Core, V};
use super::fw_rvbm_words::CTX;

/// VERIFIED: first PM word of the two coefficient banks, `[b0, b1, b2, a1, a2]` each, as the
/// `I9` loads of the generated port (`fw_rvbm_steps_wrap.rs`); checked by the tests below.
const BANK: [u32; 2] = [0x9437A, 0x9437F];
/// VERIFIED: offset from `CTX` of the four stereo frames between the stages (same source and
/// check).
const WORK: usize = 10;
/// VERIFIED: offsets from `CTX` of the states `[s1 L, s1 R, s2 L, s2 R]` of the three stages of
/// each bank (same source and check).
const STATE: [[usize; 3]; 2] = [[18, 22, 26], [30, 34, 38]];

/// Four stereo frames as data words.
type Words = [[u32; 2]; 4];

#[inline(always)]
fn load<F: Fp>(w: [u32; 2]) -> [F; 2] {
    [F::from_word(w[0]), F::from_word(w[1])]
}

/// One transposed direct form II biquad over four frames, both channels. The output is fed back
/// at register precision; the caller stores the truncated words. `state` is loaded once and
/// stored once, as the routine does.
#[inline(always)]
fn stage<F: Fp>(c: &[[F; 2]; 5], state: &mut [[u32; 2]; 2], x: &Words) -> Words {
    let [mut s1, mut s2] = [load::<F>(state[0]), load::<F>(state[1])];
    let mut out = [[0u32; 2]; 4];
    for (x, out) in x.iter().zip(&mut out) {
        let x = load::<F>(*x);
        let y = F::add2(F::mul2(x, c[0]), s1);
        s1 = F::sub2(F::add2(F::mul2(x, c[1]), s2), F::mul2(c[3], y));
        s2 = F::sub2(F::mul2(x, c[2]), F::mul2(c[4], y));
        *out = [y[0].to_word(), y[1].to_word()];
    }
    *state = [
        [s1[0].to_word(), s1[1].to_word()],
        [s2[0].to_word(), s2[1].to_word()],
    ];
    out
}

/// `mem` index of the word at `addr`; the routine's addresses all lie inside their windows.
#[inline(always)]
fn at<F: Fp>(core: &Core<F>, addr: u32) -> usize {
    core.slot(addr).map_or(0, |(s, _)| s)
}

#[inline(always)]
fn pair(mem: &[u32], at: usize) -> [u32; 2] {
    [mem[at], mem[at + 1]]
}

#[inline(always)]
fn frames(mem: &[u32], at: usize) -> Words {
    [0, 2, 4, 6].map(|k| pair(mem, at + k))
}

#[inline(always)]
fn put(mem: &mut [u32], at: usize, w: &[[u32; 2]]) {
    mem[at..at + 2 * w.len()].copy_from_slice(w.as_flattened());
}

/// The three stages of one bank over `x`, with the coefficients at `coef` and the context at
/// `ctx`.
#[inline(always)]
fn bank<F: Fp>(
    mem: &mut [u32],
    coef: usize,
    ctx: usize,
    states: [usize; 3],
    mut x: Words,
) -> Words {
    let c: [[F; 2]; 5] = [0, 1, 2, 3, 4].map(|k| [F::from_word(mem[coef + k]); 2]);
    for off in states {
        let s = ctx + off;
        let mut state = [pair(mem, s), pair(mem, s + 2)];
        x = stage(&c, &mut state, &x);
        put(mem, s, &state);
    }
    x
}

impl<F: Fp> Core<F> {
    /// One call on the four frames at `I0`, in place, with the context at `I1`.
    pub(super) fn rvbm_wrapper_flat(&mut self) {
        // Looked up once: the context row and the frame buffer are each one window.
        let input = at(self, self.i[0]);
        let ctx = at(self, CTX - 32) + 32;
        let coef = [at(self, BANK[0]), at(self, BANK[1])];
        let work = ctx + WORK;

        let dry = frames(&self.mem, input);
        let x = bank::<F>(&mut self.mem, coef[0], ctx, STATE[0], dry);
        put(&mut self.mem, work, &x);
        // The core takes the filtered frames 0 and 2 and returns one output pair per half.
        self.rg[12] = [V::W(x[0][0]), V::W(x[0][1])];
        self.rg[14] = [V::W(x[2][0]), V::W(x[2][1])];
        self.rvbm_core();
        let [a, b] = [12, 14].map(|r| [self.rg[r][0].wd(), self.rg[r][1].wd()]);
        let wet = bank::<F>(&mut self.mem, coef[1], ctx, STATE[1], [a, a, b, b]);
        put(&mut self.mem, work, &wet);

        // Mix: dry frames times `c[-28]` plus the wet frames, then `c[42]` left, `c[43]` right.
        let dry_gain: [F; 2] = [F::from_word(self.mem[ctx - 28]); 2];
        let out_gain: [F; 2] = load([self.mem[ctx + 42], self.mem[ctx + 43]]);
        let out: Words = [0, 1, 2, 3].map(|k| {
            let (d, w) = (load::<F>(dry[k]), load::<F>(wet[k]));
            F::mul2(F::add2(F::mul2(d, dry_gain), w), out_gain).map(F::to_word)
        });
        put(&mut self.mem, input, &out);
    }
}

#[cfg(test)]
mod tests {
    use super::super::fw_rvbm::ReverbMulti;
    use super::super::fw_rvbm_steps_wrap::STATIC_STEPS_WRAP;
    use super::*;

    /// `0xB1000`, the frame buffer (`fw_rvbm.rs`).
    const IN: u32 = 0xB1000;

    /// Every word the reverb can hold: the context row, the frames, the PM block and both rings.
    fn image<F: Fp>(r: &ReverbMulti<F>) -> Vec<u32> {
        r.core.mem.to_vec()
    }

    /// One call of the generated wrapper, as `ReverbMulti::run_block4` calls the flat one.
    fn generated<F: Fp>(r: &mut ReverbMulti<F>, frames: &mut [[f32; 2]; 4]) {
        let c = &mut r.core;
        for (k, v) in frames.iter().flatten().enumerate() {
            c.wr(IN + k as u32, v.to_bits());
        }
        (c.i[0], c.i[1]) = (IN, CTX);
        c.rvbm_wrapper();
        for (k, v) in frames.iter_mut().flatten().enumerate() {
            *v = f32::from_bits(c.rd(IN + k as u32));
        }
    }

    /// Left and right differ everywhere, with levels spread over many binades (the far add),
    /// signed zeros and silence.
    fn input(call: u32, seed: &mut u32) -> [[f32; 2]; 4] {
        std::array::from_fn(|_| {
            [0, 1].map(|ch| {
                *seed ^= *seed << 13;
                *seed ^= *seed >> 17;
                *seed ^= *seed << 5;
                let level = [1.0, 0.3, 1e-9, 1e-20, 0.0, -0.0, 4.0][(call / 37 + ch) as usize % 7];
                (*seed as i32 as f32) * 2e-10 * level
            })
        })
    }

    fn same_as_generated<F: Fp>(calls: u32) {
        for rvb_type in ReverbMulti::<F>::TYPES {
            for color in 0..3 {
                let (Some(mut flat), Some(mut port)) = (
                    ReverbMulti::<F>::new(rvb_type),
                    ReverbMulti::<F>::new(rvb_type),
                ) else {
                    continue;
                };
                assert!(flat.set_color(color) && port.set_color(color));
                // A dry share too: the wet of some types is mono.
                flat.set_amount_words(0.8, 0.5, true);
                port.set_amount_words(0.8, 0.5, true);
                // The captured left and right output gains are equal; unequal ones show a swap.
                if color == 1 {
                    flat.core.wr(CTX + 43, 0.4f32.to_bits());
                    port.core.wr(CTX + 43, 0.4f32.to_bits());
                }
                // The captured banks are equal and their `a1` is zero: distinct words show a
                // swapped bank or a wrong `a1` term.
                if color == 2 {
                    let words = [
                        0.29f32, 0.57, 0.28, -0.11, 0.17, 0.31, 0.55, 0.27, 0.13, 0.15,
                    ];
                    for (k, w) in words.into_iter().enumerate() {
                        flat.core.wr(BANK[0] + k as u32, w.to_bits());
                        port.core.wr(BANK[0] + k as u32, w.to_bits());
                    }
                }
                flat.never_skip();
                port.never_skip();
                let mut seed = 0x1234_5677 + rvb_type as u32;
                // A swapped lane only shows where left and right differ.
                let mut unequal = false;
                for call in 0..calls {
                    let mut a = input(call, &mut seed);
                    let mut b = a;
                    flat.process_block4(&mut a);
                    generated(&mut port, &mut b);
                    let bits = |x: [[f32; 2]; 4]| x.map(|f| f.map(f32::to_bits));
                    assert_eq!(
                        bits(a),
                        bits(b),
                        "type {rvb_type} colour {color} call {call}"
                    );
                    unequal |= a.iter().any(|f| f[0].to_bits() != f[1].to_bits());
                    if call % 61 == 0 || call + 1 == calls {
                        let at = image(&flat)
                            .iter()
                            .zip(image(&port))
                            .position(|(x, y)| *x != y);
                        assert_eq!(at, None, "type {rvb_type} colour {color} call {call}");
                    }
                }
                assert!(unequal, "type {rvb_type} colour {color}: left equals right");
                assert!(
                    port.core.ticks() > STATIC_STEPS_WRAP,
                    "the port did not run"
                );
            }
        }
    }

    /// A word with the sign of a NaN removed: the single itself, or the packed short floats of
    /// the rings (largest magnitude). Rust leaves the sign of a computed NaN open (x86 and
    /// aarch64 differ, and operands may be commuted), so no port can promise it.
    fn any_nan(w: u32) -> u32 {
        if f32::from_bits(w).is_nan() {
            return f32::NAN.to_bits();
        }
        let mut w = w;
        // (magnitude, sign) of the low and the high half
        for (top, sign) in [(0x7FFF, 0x8000), (0x7FFF_0000, 0x8000_0000)] {
            if w & top == top {
                w &= !sign;
            }
        }
        w
    }

    /// Infinities and NaNs against the zeros the routine multiplies by all the time: `a1` of
    /// both banks and the dry gain at full amount. `E40::mul` gives +0 for any zero operand.
    #[test]
    fn non_finite_input_leaves_the_words_of_the_generated_port() {
        use super::super::fw_ext40::E40;
        for bad in [f32::INFINITY, f32::NEG_INFINITY, f32::NAN] {
            let mut flat = ReverbMulti::<E40>::new(2).unwrap();
            let mut port = ReverbMulti::<E40>::new(2).unwrap();
            flat.never_skip();
            port.never_skip();
            for call in 0..40 {
                let mut a = [[0.25, 0.0]; 4];
                if call == 3 {
                    a[0] = [bad, 0.0];
                }
                let mut b = a;
                flat.process_block4(&mut a);
                generated(&mut port, &mut b);
                let bits = |x: [[f32; 2]; 4]| x.map(|f| f.map(|v| any_nan(v.to_bits())));
                assert_eq!(bits(a), bits(b), "{bad} call {call}");
                let at = image(&flat)
                    .iter()
                    .zip(image(&port))
                    .position(|(x, y)| any_nan(*x) != any_nan(y));
                assert_eq!(at, None, "{bad} call {call}");
            }
        }
    }

    #[test]
    fn the_flat_wrapper_leaves_every_word_of_the_generated_port() {
        same_as_generated::<super::super::fw_ext40::E40>(600);
        same_as_generated::<f32>(200);
    }
}
