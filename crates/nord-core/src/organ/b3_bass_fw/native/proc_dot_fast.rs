//! Fast mode (f64 registers, see `fastops`) of Bass processor `0x122296`, section 1: the three weighted sums of the ring, the first biquad
//! and the delay line (one frame up to the second oscillator set).
//!
//! The ring frames (`i4` / `i10` pointers from the table at `0xB470C`) are summed with 13, 16 and 7
//! pass dot products; every dot product is the same two lane multiply add chain.

use super::super::Machine;
use super::fastops::{ffadd, ffmul, ffpass, ffsub, ld, ldbf, ldpf, stpf};
use super::ops::{at, cross, iadd, ldp, op2, op22, set2, swap, w, R};
use super::proc_dot::Ptr;

/// [`super::proc_dot::chains`] on `f64`: the same even / odd chains; a zero factor adds nothing.
#[inline(always)]
pub(super) fn chains_fast<F: Fn(u32) -> u32>(
    m: &Machine,
    xs: F,
    y: u32,
    pairs: u32,
    lane: u32,
) -> u64 {
    let (mut even, mut odd) = (0f64, 0f64);
    for k in 0..pairs {
        let (yw, xv) = (
            m.rd(y.wrapping_add(2 * k + lane)),
            m.rd(xs(k).wrapping_add(lane)),
        );
        if yw & 0x7F80_0000 == 0 || xv & 0x7F80_0000 == 0 {
            continue;
        }
        let t = f64::from_bits(ld(xv)) * f64::from_bits(ld(yw));
        if k & 1 == 0 {
            even += t;
        } else {
            odd += t;
        }
    }
    (even + odd).to_bits()
}

#[inline(always)]
fn dot(m: &Machine, r: &mut R, x0: u32, y0: u32, pairs: u32) {
    let res = [
        chains_fast(m, |k| x0.wrapping_add(2 * k), y0, pairs, 0),
        chains_fast(m, |k| x0.wrapping_add(2 * k), y0, pairs, 1),
    ];
    r[0] = ffadd(res[0], res[1]);
    r[16] = ffadd(res[1], res[0]);
}

/// Frame part 1: the dot products 1 and 2 with the first biquad between them; leaves `r0`.
pub(super) fn part1_fast(m: &mut Machine, r: &mut R, p: &Ptr, f: u32) {
    let i1 = p.i3;
    let mut i10 = m.rd(0xB_33BE);
    ldp(m, r, 1, 0xB_33BA);
    set2!(r, 0, 0xB_32E8);
    op2!(r, iadd, 0, 0, 1);
    let i4 = w(r[0]);
    dot(m, r, i4, i10, 28);
    i10 = i10.wrapping_add(56);
    let m3 = m.rd(0xB_33BC);
    ldpf(m, r, 1, at(p.i2, -32));
    set2!(r, 2, 0);
    swap!(r, 2, 1);
    cross!(r, 2, 1);
    op2!(r, ffadd, 1, 1, 2);
    op2!(r, ffadd, 0, 0, 1);
    ldbf(m, r, 3, at(i1, 11));
    ldpf(m, r, 12, at(p.i3, 16));
    op2!(r, ffmul, 8, 0, 3);
    ldbf(m, r, 4, at(i1, 12));
    ldpf(m, r, 11, at(p.i3, 18));
    op22!(r, ffmul, 13, 0, 4; ffadd, 5, 8, 12);
    ldbf(m, r, 6, at(i1, 13));
    ldbf(m, r, 3, at(i1, 14));
    op22!(r, ffmul, 12, 3, 5; ffadd, 11, 11, 13);
    ldbf(m, r, 7, at(i1, 15));
    op22!(r, ffmul, 3, 0, 6; ffsub, 6, 11, 12);
    op2!(r, ffmul, 2, 7, 5);
    stpf(m, r, 6, at(p.i3, 16));
    op2!(r, ffsub, 6, 3, 2);
    op2!(r, ffpass, 10, 5, 5);
    stpf(m, r, 6, at(p.i3, 18));
    i10 = i10.wrapping_add(24);
    ldp(m, r, 1, 0xB_33BA);
    set2!(r, 0, 0xB_32F4);
    op2!(r, iadd, 0, 0, 1);
    let i4 = w(r[0]);
    dot(m, r, i4, i10, 34);
    let i6 = at(p.i2, -28);
    ldpf(m, r, 1, i6.wrapping_add(m3));
    set2!(r, 2, 0);
    swap!(r, 2, 1);
    cross!(r, 2, 1);
    op2!(r, ffadd, 1, 1, 2);
    op2!(r, ffadd, 0, 0, 1);
    op2!(r, ffadd, 0, 0, 10);
    let _ = f;
}

#[cfg(test)]
mod tests {
    use super::super::tests::seeded;
    use super::*;

    #[test]
    fn a_zero_window_gives_zero_and_the_fast_chain_is_close_to_the_exact_one() {
        let z = Machine::new();
        assert_eq!(chains_fast(&z, |k| 0xB_4000 + k, 0xC_0200, 4, 0), 0);
        let m = seeded(7);
        let v = f64::from_bits(chains_fast(&m, |k| 0xB_4000 + k, 0xC_0200, 4, 0));
        let e = f32::from_bits(
            (super::super::proc_dot::chains(&m, |k| 0xB_4000 + k, 0xC_0200, 4, 0) >> 8) as u32,
        );
        assert!(
            (v - f64::from(e)).abs() <= 1e-6 * v.abs().max(1e-30),
            "{v} {e}"
        );
    }
}
