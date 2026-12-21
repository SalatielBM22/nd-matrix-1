//! Pair-register machine with the **40-bit extended-precision registers** of the SHARC core, for
//! the opt-in exact CHOR variation port ([`super::fw_chorus5x`]). [`super::fw_pe`] keeps registers
//! as f32 words, which is the root of the CHOR 5 null of -90 dB against the firmware
//! ([`docs/research/fx-chor5-ext40.md`]); this machine keeps the 8 extension bits.
//!
//! A register is the raw 40-bit word `word << 8 | ext`: sign, 8 exponent bits and a 31 bit
//! fraction (32 bit significand). A float compute rounds to nearest even on that 32 bit
//! significand, a store to a 32-bit memory word keeps the upper 32 bits (the significand
//! truncated to 24 bits), an integer or shifter operation reads and writes the upper 32 bits.
//!
//! VERIFIED: rounding and store rules equal `tools/fx_biquad_check.py` (`ext40`, `store32`), which
//! the Python twin `tools/fx_pe.py` uses against the `sharc-fx` oracle; the null of the port that
//! uses this machine against the live oracle is in `docs/research/fx-chor5-ext40.md`.
//! ASSUMED: sums and products go through f64 before the 32 bit rounding (a double rounding that
//! differs from the exact result in about 1 of 2^20 operations); a zero exponent field flushes to
//! zero and overflow is not modelled (neither occurs in the CHOR routine).

use super::fw_pe::Mem;

/// Register pair as raw 40-bit words: element `PEx`, element `PEy`.
pub(super) type Q = [u64; 2];

const SIGN: u64 = 1 << 39;

/// Raw register from a 32-bit word (integer or float word, extension bits zero).
fn raw(w: u32) -> u64 {
    u64::from(w) << 8
}

/// Upper 32 bits of a raw register (what an integer operation or a store sees).
fn word(q: u64) -> u32 {
    (q >> 8) as u32
}

/// The value of a raw 40-bit float register (exact in f64); a zero exponent field is zero.
pub(super) fn decode(q: u64) -> f64 {
    let e = ((q >> 31) & 0xFF) as i32;
    if e == 0 {
        return 0.0;
    }
    let sig = (1u64 << 31) | (q & 0x7FFF_FFFF);
    let v = sig as f64 * 2f64.powi(e - 127 - 31);
    if q & SIGN != 0 {
        -v
    } else {
        v
    }
}

/// Rounds `v` to a 32 bit significand (nearest even) and packs it as a raw 40-bit register.
pub(super) fn encode(v: f64) -> u64 {
    if v == 0.0 || !v.is_finite() {
        return 0;
    }
    let bits = v.to_bits();
    let sign = if bits >> 63 != 0 { SIGN } else { 0 };
    let mut e = ((bits >> 52) & 0x7FF) as i32 - 1023;
    let sig = (1u64 << 52) | (bits & ((1u64 << 52) - 1));
    let (mut q, rem) = (sig >> 21, sig & ((1 << 21) - 1));
    let half = 1u64 << 20;
    if rem > half || (rem == half && q & 1 == 1) {
        q += 1;
        if q == 1 << 32 {
            q >>= 1;
            e += 1;
        }
    }
    let biased = e + 127;
    if biased <= 0 {
        return 0;
    }
    sign | ((biased.min(254) as u64) << 31) | (q & 0x7FFF_FFFF)
}

fn lift2(a: Q, b: Q, f: impl Fn(f64, f64) -> f64) -> Q {
    [0, 1].map(|c| encode(f(decode(a[c]), decode(b[c]))))
}

pub(super) fn fadd(a: Q, b: Q) -> Q {
    lift2(a, b, |x, y| x + y)
}

pub(super) fn fsub(a: Q, b: Q) -> Q {
    lift2(a, b, |x, y| x - y)
}

pub(super) fn fmul(a: Q, b: Q) -> Q {
    lift2(a, b, |x, y| x * y)
}

pub(super) fn fabs(a: Q) -> Q {
    a.map(|q| q & !SIGN)
}

/// `Rn = TRUNC Fx`: toward zero to a signed word (in the upper 32 bits).
pub(super) fn ftrunc(a: Q) -> Q {
    a.map(|q| raw(decode(q).trunc().clamp(-2147483648.0, 2147483647.0) as i32 as u32))
}

/// `Fn = FLOAT Rx BY Ry`: the signed integer `a` times `2^b` (exact: a 32 bit significand).
pub(super) fn ffloat(a: Q, b: Q) -> Q {
    [0, 1].map(|c| encode(f64::from(word(a[c]) as i32) * 2f64.powi(word(b[c]) as i32)))
}

pub(super) fn iadd(a: Q, b: Q) -> Q {
    [0, 1].map(|c| raw(word(a[c]).wrapping_add(word(b[c]))))
}

pub(super) fn ineg(a: Q) -> Q {
    a.map(|q| raw(word(q).wrapping_neg()))
}

pub(super) fn imm(w: u32) -> Q {
    [raw(w); 2]
}

/// One effect of an instruction (all values are computed before any is applied).
#[derive(Clone, Copy)]
pub(super) enum Eff {
    W(usize, Q),
    Wx(usize, u64),
    Wy(usize, u64),
    St(u32, Q),
    Di(usize, u32),
    Dm(usize, u32),
    Dl(usize, u32),
    Db(usize, u32),
}
pub(super) use Eff::{Db, Di, Dl, Dm, St, Wx, Wy, W};

/// Registers, DAG registers and memory of one routine run.
pub(super) struct Pe40<M: Mem> {
    pub(super) x: [u64; 16],
    pub(super) y: [u64; 16],
    pub(super) i: [u32; 8],
    pub(super) m: [u32; 8],
    pub(super) l: [u32; 8],
    pub(super) b: [u32; 8],
    pub(super) mem: M,
}

impl<M: Mem> Pe40<M> {
    pub(super) fn new(mem: M, i0: u32, i1: u32) -> Self {
        let mut pe = Self {
            x: [0; 16],
            y: [0; 16],
            i: [0; 8],
            m: [0; 8],
            l: [0; 8],
            b: [0; 8],
            mem,
        };
        (pe.i[0], pe.i[1]) = (i0, i1);
        (pe.m[1], pe.m[2]) = (1, 2);
        pe
    }

    pub(super) fn r(&self, n: usize) -> Q {
        [self.x[n], self.y[n]]
    }

    /// Upper 32 bits of `PEx.Rn` (an integer use of the register).
    pub(super) fn xw(&self, n: usize) -> u32 {
        word(self.x[n])
    }

    /// Upper 32 bits of `PEy.Sn`.
    pub(super) fn yw(&self, n: usize) -> u32 {
        word(self.y[n])
    }

    pub(super) fn rd(&self, addr: u32) -> u32 {
        self.mem.rd(addr)
    }

    pub(super) fn ld(&self, addr: u32) -> Q {
        [
            raw(self.mem.rd(addr)),
            raw(self.mem.rd(addr.wrapping_add(1))),
        ]
    }

    /// Load through `I1`: `BDCST1` copies the `PEx` word to both elements.
    pub(super) fn ldb(&self, addr: u32) -> Q {
        [raw(self.mem.rd(addr)); 2]
    }

    pub(super) fn a(&self, i: usize, off: i32) -> u32 {
        self.i[i].wrapping_add(off as u32)
    }

    /// Pre-modify address `Ii + Mm`: no write back and no circular wrap (as `Pe::plain`).
    pub(super) fn plain(&self, i: usize, m: usize) -> u32 {
        self.i[i].wrapping_add(self.m[m])
    }

    /// `Ii` modified by `Mm`, wrapping inside the circular buffer `Li` / `Bi` (as `Pe::dmod`).
    pub(super) fn dmod(&self, i: usize, m: usize) -> u32 {
        let (cur, step, len, base) = (self.i[i], self.m[m], self.l[i], self.b[i]);
        let next = cur.wrapping_add(step);
        if len == 0 {
            next
        } else if (step as i32) >= 0 {
            if next >= base.wrapping_add(len) {
                next.wrapping_sub(len)
            } else {
                next
            }
        } else if next < base {
            next.wrapping_add(len)
        } else {
            next
        }
    }

    pub(super) fn apply(&mut self, effs: &[Eff]) {
        for e in effs {
            match *e {
                W(n, q) => (self.x[n], self.y[n]) = (q[0], q[1]),
                Wx(n, v) => self.x[n] = v,
                Wy(n, v) => self.y[n] = v,
                St(a, q) => {
                    self.mem.wr(a, word(q[0]));
                    self.mem.wr(a.wrapping_add(1), word(q[1]));
                }
                Di(n, v) => self.i[n] = v,
                Dm(n, v) => self.m[n] = v,
                Dl(n, v) => self.l[n] = v,
                Db(n, v) => (self.b[n], self.i[n]) = (v, v),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Flat(Vec<u32>);

    impl Mem for Flat {
        fn rd(&self, addr: u32) -> u32 {
            self.0[addr as usize]
        }
        fn wr(&mut self, addr: u32, word: u32) {
            self.0[addr as usize] = word;
        }
    }

    fn f(v: f64) -> Q {
        [encode(v); 2]
    }

    #[test]
    fn an_f32_word_round_trips_through_the_register() {
        for w in [1.0f32, -0.3, 75.311_86, 1e-3, 123_456.7] {
            let q = raw(w.to_bits());
            assert_eq!(decode(q), f64::from(w));
            assert_eq!(encode(f64::from(w)), q);
        }
    }

    #[test]
    fn a_float_compute_keeps_a_32_bit_significand_and_a_store_truncates_to_24() {
        // 1 + 2^-30 is exact in the 40-bit register and invisible in an f32.
        let r = fadd(f(1.0), f(2f64.powi(-30)));
        assert_eq!(decode(r[0]), 1.0 + 2f64.powi(-30));
        let mut pe = Pe40::new(Flat(vec![0; 8]), 0, 4);
        pe.apply(&[W(1, r), St(2, r)]);
        assert_eq!(
            pe.mem.0[2],
            1.0f32.to_bits(),
            "the store drops the 8 extension bits"
        );
        // Round to nearest even on the 32 bit significand: 1 + 2^-32 is a tie to even.
        assert_eq!(decode(fadd(f(1.0), f(2f64.powi(-32)))[0]), 1.0);
        assert_eq!(
            decode(fadd(f(1.0), f(3.0 * 2f64.powi(-33)))[0]),
            1.0 + 2f64.powi(-31)
        );
    }

    #[test]
    fn trunc_float_and_integer_ops_use_the_upper_word() {
        assert_eq!(word(ftrunc(f(-2.7))[0]) as i32, -2);
        assert_eq!(
            decode(ffloat(imm((-4i32) as u32), imm((-1i32) as u32))[0]),
            -2.0
        );
        // A 32 bit integer is exact as a float (the f32 port rounds it to 24 bits).
        let n = 0x7654_3211u32;
        assert_eq!(
            decode(ffloat(imm(n), imm((-31i32) as u32))[0]),
            f64::from(n) * 2f64.powi(-31)
        );
        assert_eq!(word(iadd(imm(u32::MAX), imm(2))[0]), 1);
        assert_eq!(word(ineg(imm(5))[0]) as i32, -5);
        assert_eq!(decode(fabs(f(-3.5))[0]), 3.5);
    }

    #[test]
    fn a_swap_moves_the_whole_register() {
        let mut pe = Pe40::new(Flat(vec![0; 8]), 0, 4);
        let a = encode(1.0 + 2f64.powi(-30));
        pe.apply(&[W(1, [0, a]), W(2, [0, 0])]);
        pe.apply(&[Wx(2, pe.y[1]), Wy(1, pe.x[2])]);
        assert_eq!(
            (pe.x[2], pe.y[1]),
            (a, 0),
            "a swap carries the extension bits"
        );
        assert_eq!(pe.ld(0), [0, 0]);
        assert_eq!(pe.plain(0, 2), 2);
    }
}
