//! B3 processor `0x121E2B`: the start of a frame (the 40 pair dot product of the ring) and the
//! mix before the output stage. The sections between them that equal the Bass processor are in
//! [`super::proc_lat`] and [`super::proc_out`]; the B3 only filters are in [`super::b3_mid`].

use super::super::Machine;
use super::lane::Lane;
use super::ops::{at, cross, iadd, ldp, op2, set2, swap, w, R};
use super::proc_dot::Ptr;

/// Ring of the B3 wheels (the frame offset is `DM 0xB33BA`).
///
/// VERIFIED: address and [`PAIRS`] = the rows of `0x121E2B` (OS v1.66), checked bit for bit
/// against the interpreter by `native::tests_b3`.
pub(super) const RING: u32 = 0xB_3300;
/// Pairs of one ring dot product (VERIFIED, see [`RING`]).
pub(super) const PAIRS: u32 = 40;

/// The two lane sums of the ring at `DM(0xB33BA)` against the weights at `y0`.
#[inline(always)]
pub(super) fn ring_dot<F: Lane>(m: &Machine, r: &mut R, y0: u32) -> [u64; 2] {
    ldp(m, r, 1, 0xB_33BA);
    set2!(r, 0, RING);
    op2!(r, iadd, 0, 0, 1);
    let x0 = w(r[0]);
    [
        F::chains(m, |k| x0.wrapping_add(2 * k), y0, PAIRS, 0),
        F::chains(m, |k| x0.wrapping_add(2 * k), y0, PAIRS, 1),
    ]
}

/// Frame start: the first ring dot product plus the delayed pair; leaves `r0`.
pub(super) fn head<F: Lane>(m: &mut Machine, r: &mut R, p: &Ptr) {
    let res = ring_dot::<F>(m, r, m.rd(0xB_33BE));
    r[0] = F::add(res[0], res[1]);
    r[16] = F::add(res[1], res[0]);
    let m3 = m.rd(0xB_33BC);
    F::load_pair(m, r, 1, at(p.i2, -32).wrapping_add(m3));
    set2!(r, 2, 0);
    swap!(r, 2, 1);
    cross!(r, 2, 1);
    op2!(r, F::add, 1, 1, 2);
    op2!(r, F::add, 0, 0, 1);
}

/// Mix after the second delay line: `r0 * 16` plus the stored middle section times a level.
pub(super) fn mix<F: Lane>(m: &mut Machine, r: &mut R, p: &Ptr, i7: u32) {
    for _ in 0..4 {
        op2!(r, F::add, 0, 0, 0);
    }
    F::load_both(m, r, 3, at(p.i3, -14));
    F::load_pair(m, r, 1, at(i7, -14));
    op2!(r, F::mul, 1, 1, 3);
    op2!(r, F::add, 0, 0, 1);
}

#[cfg(test)]
mod tests {
    use super::super::lane::Exact;
    use super::super::tests::seeded;
    use super::*;

    #[test]
    fn the_mix_is_sixteen_times_the_input_without_a_stored_section() {
        let mut m = seeded(3);
        let p = Ptr {
            i2: 0xB_4000,
            i3: 0xB_4040,
            i10: 0xB_4080,
            i11: 0xB_40C0,
        };
        m.wr(at(p.i3, -14), 0);
        m.wr(at(0xB_4100, -14), 0);
        m.wr(at(0xB_4100, -13), 0);
        let mut r: R = [0; 32];
        r[0] = u64::from(0.25f32.to_bits()) << 8;
        mix::<Exact>(&mut m, &mut r, &p, 0xB_4100);
        assert_eq!(f32::from_bits(w(r[0])), 4.0);
    }
}
