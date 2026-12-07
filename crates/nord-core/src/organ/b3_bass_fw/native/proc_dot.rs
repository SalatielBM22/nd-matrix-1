//! Bass processor `0x122296`, section 1: the three weighted sums of the ring, the first biquad
//! and the delay line (one frame up to the second oscillator set).
//!
//! The ring frames (`i4` / `i10` pointers from the table at `0xB470C`) are summed with 13, 16 and 7
//! pass dot products; every dot product is the same two lane multiply add chain.

use super::super::f40;
use super::super::Machine;
use super::ops::{
    at, cross, fadd, fmul, fpass, fsub, iadd, ldb, ldp, mac, op2, op22, set2, stp, swap, w, R,
};

/// Pointers the frame needs from the call set up.
pub(super) struct Ptr {
    pub i2: u32,
    pub i3: u32,
    pub i11: u32,
    pub i10: u32,
}

/// Sum of `pairs` products of the words at `x` and `y` (pairs of lane words `a`, `a + 1`),
/// for lane `lane`: the even pairs accumulate in one chain, the odd ones in another that starts
/// from the routine's initial `0 - pass(0)`; the result is `even + odd`.
#[inline(always)]
pub(super) fn chains<F: Fn(u32) -> u32>(m: &Machine, xs: F, y: u32, pairs: u32, lane: u32) -> u64 {
    let zero = f40::pass(0);
    let mut odd = f40::add(f40::add(0, zero, true), zero, false);
    let mut even = 0u64;
    for k in 0..pairs {
        let yw = m.rd(y.wrapping_add(2 * k + lane));
        let xv = m.rd(xs(k).wrapping_add(lane));
        if k & 1 == 0 {
            even = mac(even, xv, yw);
        } else {
            odd = mac(odd, xv, yw);
        }
    }
    f40::add(even, odd, false)
}

/// One of the three dot products of the frame: `pairs` ring pairs from `x0` against the
/// weights from `y0`; leaves `r0` as the routine does (`r0 = s + s'` of the two lane sums).
#[inline(always)]
fn dot(m: &Machine, r: &mut R, x0: u32, y0: u32, pairs: u32) {
    let res = [
        chains(m, |k| x0.wrapping_add(2 * k), y0, pairs, 0),
        chains(m, |k| x0.wrapping_add(2 * k), y0, pairs, 1),
    ];
    r[0] = f40::add(res[0], res[1], false);
    r[16] = f40::add(res[1], res[0], false);
}

/// Frame part 1: the dot products 1 and 2 with the first biquad between them; leaves `r0`.
pub(super) fn part1(m: &mut Machine, r: &mut R, p: &Ptr, f: u32) {
    let i1 = p.i3;
    let mut i10 = m.rd(0xB_33BE);
    ldp(m, r, 1, 0xB_33BA);
    set2!(r, 0, 0xB_32E8);
    op2!(r, iadd, 0, 0, 1);
    let i4 = w(r[0]);
    dot(m, r, i4, i10, 28);
    i10 = i10.wrapping_add(56);
    let m3 = m.rd(0xB_33BC);
    ldp(m, r, 1, at(p.i2, -32));
    set2!(r, 2, 0);
    swap!(r, 2, 1);
    cross!(r, 2, 1);
    op2!(r, fadd, 1, 1, 2);
    op2!(r, fadd, 0, 0, 1);
    ldb(m, r, 3, at(i1, 11));
    ldp(m, r, 12, at(p.i3, 16));
    op2!(r, fmul, 8, 0, 3);
    ldb(m, r, 4, at(i1, 12));
    ldp(m, r, 11, at(p.i3, 18));
    op22!(r, fmul, 13, 0, 4; fadd, 5, 8, 12);
    ldb(m, r, 6, at(i1, 13));
    ldb(m, r, 3, at(i1, 14));
    op22!(r, fmul, 12, 3, 5; fadd, 11, 11, 13);
    ldb(m, r, 7, at(i1, 15));
    op22!(r, fmul, 3, 0, 6; fsub, 6, 11, 12);
    op2!(r, fmul, 2, 7, 5);
    stp(m, r, 6, at(p.i3, 16));
    op2!(r, fsub, 6, 3, 2);
    op2!(r, fpass, 10, 5, 5);
    stp(m, r, 6, at(p.i3, 18));
    i10 = i10.wrapping_add(24);
    ldp(m, r, 1, 0xB_33BA);
    set2!(r, 0, 0xB_32F4);
    op2!(r, iadd, 0, 0, 1);
    let i4 = w(r[0]);
    dot(m, r, i4, i10, 34);
    let i6 = at(p.i2, -28);
    ldp(m, r, 1, i6.wrapping_add(m3));
    set2!(r, 2, 0);
    swap!(r, 2, 1);
    cross!(r, 2, 1);
    op2!(r, fadd, 1, 1, 2);
    op2!(r, fadd, 0, 0, 1);
    op2!(r, fadd, 0, 0, 10);
    let _ = f;
}

#[cfg(test)]
mod tests {
    use super::super::tests::seeded;
    use super::*;

    #[test]
    fn a_zero_window_gives_a_zero_dot_product_and_a_seeded_one_does_not() {
        let z = Machine::new();
        assert_eq!(chains(&z, |k| 0xB_4000 + k, 0xC_0200, 4, 0), 0);
        let m = seeded(7);
        let v = chains(&m, |k| 0xB_4000 + k, 0xC_0200, 4, 0);
        assert_ne!(v, 0);
        assert_eq!(v, chains(&m, |k| 0xB_4000 + k, 0xC_0200, 4, 0));
    }
}
