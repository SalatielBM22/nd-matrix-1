//! The arithmetic of a lane: the exact 40 bit float of the firmware ([`Exact`]) or `f64`
//! ([`Fast`], see [`super::fastops`]). The B3 only sections are written once over this trait.

use super::super::f40;
use super::super::Machine;
use super::fastops::{ffadd, ffmul, ffpass, ffsub, ld, ldbf, ldpf, stpf};
use super::ops::{big, fadd, fmul, fpass, fsub, ldb, ldp, stp, R};
use super::proc_dot::chains;
use super::proc_dot_fast::chains_fast;

/// Float operations, memory transfers and flag tests of one arithmetic.
pub(super) trait Lane {
    fn mul(a: u64, b: u64) -> u64;
    fn add(a: u64, b: u64) -> u64;
    fn sub(a: u64, b: u64) -> u64;
    fn pass(a: u64, b: u64) -> u64;
    /// `clip a by b`: `a` limited to `+-|b|`.
    fn clip(a: u64, b: u64) -> u64;
    /// The `gt` condition of a float result: above zero.
    fn positive(v: u64) -> bool;
    /// The `lt` condition of a float result: below zero.
    fn negative(v: u64) -> bool;
    /// Register value of a stored float word.
    fn constant(word: u32) -> u64;
    fn load_pair(m: &Machine, r: &mut R, d: usize, a: u32);
    fn load_both(m: &Machine, r: &mut R, d: usize, a: u32);
    fn store_pair(m: &mut Machine, r: &R, s: usize, a: u32);
    /// The even plus odd chains of a dot product for one lane.
    fn chains<X: Fn(u32) -> u32>(m: &Machine, xs: X, y: u32, pairs: u32, lane: u32) -> u64;
}

/// The firmware's 40 bit float.
pub(super) struct Exact;

impl Lane for Exact {
    #[inline(always)]
    fn mul(a: u64, b: u64) -> u64 {
        fmul(a, b)
    }
    #[inline(always)]
    fn add(a: u64, b: u64) -> u64 {
        fadd(a, b)
    }
    #[inline(always)]
    fn sub(a: u64, b: u64) -> u64 {
        fsub(a, b)
    }
    #[inline(always)]
    fn pass(a: u64, b: u64) -> u64 {
        fpass(a, b)
    }
    #[inline(always)]
    fn clip(a: u64, b: u64) -> u64 {
        f40::fclip(a, b)
    }
    #[inline(always)]
    fn positive(v: u64) -> bool {
        v >> 39 == 0 && (v >> 31) & 0xFF != 0
    }
    #[inline(always)]
    fn negative(v: u64) -> bool {
        v >> 39 == 1 && (v >> 31) & 0xFF != 0
    }
    #[inline(always)]
    fn constant(word: u32) -> u64 {
        big(word)
    }
    #[inline(always)]
    fn load_pair(m: &Machine, r: &mut R, d: usize, a: u32) {
        ldp(m, r, d, a);
    }
    #[inline(always)]
    fn load_both(m: &Machine, r: &mut R, d: usize, a: u32) {
        ldb(m, r, d, a);
    }
    #[inline(always)]
    fn store_pair(m: &mut Machine, r: &R, s: usize, a: u32) {
        stp(m, r, s, a);
    }
    #[inline(always)]
    fn chains<X: Fn(u32) -> u32>(m: &Machine, xs: X, y: u32, pairs: u32, lane: u32) -> u64 {
        chains(m, xs, y, pairs, lane)
    }
}

/// `f64` registers (not bit identical).
pub(super) struct Fast;

impl Lane for Fast {
    #[inline(always)]
    fn mul(a: u64, b: u64) -> u64 {
        ffmul(a, b)
    }
    #[inline(always)]
    fn add(a: u64, b: u64) -> u64 {
        ffadd(a, b)
    }
    #[inline(always)]
    fn sub(a: u64, b: u64) -> u64 {
        ffsub(a, b)
    }
    #[inline(always)]
    fn pass(a: u64, b: u64) -> u64 {
        ffpass(a, b)
    }
    #[inline(always)]
    fn clip(a: u64, b: u64) -> u64 {
        let (x, limit) = (f64::from_bits(a), f64::from_bits(b).abs());
        if x.abs() <= limit {
            a
        } else {
            limit.copysign(x).to_bits()
        }
    }
    #[inline(always)]
    fn positive(v: u64) -> bool {
        f64::from_bits(v) > 0.0
    }
    #[inline(always)]
    fn negative(v: u64) -> bool {
        f64::from_bits(v) < 0.0
    }
    #[inline(always)]
    fn constant(word: u32) -> u64 {
        ld(word)
    }
    #[inline(always)]
    fn load_pair(m: &Machine, r: &mut R, d: usize, a: u32) {
        ldpf(m, r, d, a);
    }
    #[inline(always)]
    fn load_both(m: &Machine, r: &mut R, d: usize, a: u32) {
        ldbf(m, r, d, a);
    }
    #[inline(always)]
    fn store_pair(m: &mut Machine, r: &R, s: usize, a: u32) {
        stpf(m, r, s, a);
    }
    #[inline(always)]
    fn chains<X: Fn(u32) -> u32>(m: &Machine, xs: X, y: u32, pairs: u32, lane: u32) -> u64 {
        chains_fast(m, xs, y, pairs, lane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_arithmetics_agree_on_the_flags_and_the_clip() {
        for x in [-2.0f32, -0.5, -0.0, 0.0, 0.5, 2.0] {
            let (e, f) = (Exact::constant(x.to_bits()), Fast::constant(x.to_bits()));
            assert_eq!(Exact::positive(e), Fast::positive(f), "{x}");
            assert_eq!(Exact::negative(e), Fast::negative(f), "{x}");
            let one = 1.0f32.to_bits();
            let clipped = Exact::clip(e, Exact::constant(one));
            assert_eq!(
                f32::from_bits((clipped >> 8) as u32),
                f64::from_bits(Fast::clip(f, Fast::constant(one))) as f32,
                "{x}"
            );
        }
    }
}
