//! B3 processor `0x121E2B`: the B3 only middle of a frame. The second ring dot product (the next
//! 40 weights), a biquad chain on the state at `i7`, the shaper on the words at `i3` (gate,
//! clip to `+-1`, square) and the filter it scales.

use super::super::Machine;
use super::b3_head::{ring_dot, PAIRS};
use super::lane::Lane;
use super::ops::{at, copy2, cross, op2, op22, set2, swap, R};
use super::proc_dot::Ptr;

/// `+1.0`, the bound of the shaper.
///
/// VERIFIED: this constant, the drive scale `0x3F333333` and the state offsets below = the rows of
/// `0x121E2B` (OS v1.66), checked bit for bit against the interpreter by `native::tests_b3`.
const ONE: u32 = 0x3F80_0000;

/// Both lanes of register `d` set to the register value `v`.
#[inline(always)]
fn set2f(r: &mut R, d: usize, v: u64) {
    r[d] = v;
    r[16 + d] = v;
}

/// Ring dot product and the biquad chain on `i7`; leaves the chain's value in `r8`.
fn filters<F: Lane>(m: &mut Machine, r: &mut R, p: &Ptr, i7: u32) {
    set2f(r, 1, F::constant(0x3F33_3333));
    op2!(r, F::mul, 0, 0, 1);
    F::store_pair(m, r, 0, at(i7, -14));
    let y0 = m.rd(0xB_33BE).wrapping_add(2 * PAIRS);
    let res = ring_dot::<F>(m, r, y0);
    let m3 = m.rd(0xB_33BC);
    F::load_pair(m, r, 1, at(p.i2, -20));
    r[8] = res[0];
    r[24] = res[1];
    F::load_pair(m, r, 4, at(p.i2, -24).wrapping_add(m3));
    op2!(r, F::sub, 5, 4, 1);
    cross!(r, 2, 8);
    op2!(r, F::add, 3, 8, 2);
    F::load_pair(m, r, 1, at(p.i2, -28).wrapping_add(m3));
    op2!(r, F::add, 1, 1, 5);
    set2!(r, 2, 0);
    swap!(r, 2, 1);
    cross!(r, 2, 1);
    op2!(r, F::add, 1, 1, 2);
    F::store_pair(m, r, 4, at(p.i2, -20));
    op2!(r, F::add, 0, 3, 1);
    F::load_pair(m, r, 8, at(i7, -18));
    swap!(r, 8, 0);
    F::load_pair(m, r, 3, at(i7, -32));
    F::load_pair(m, r, 12, at(i7, -22));
    op2!(r, F::mul, 8, 0, 3);
    F::load_pair(m, r, 4, at(i7, -30));
    F::load_pair(m, r, 11, at(i7, -20));
    op22!(r, F::mul, 13, 0, 4; F::add, 5, 8, 12);
    F::load_pair(m, r, 6, at(i7, -28));
    F::load_pair(m, r, 3, at(i7, -26));
    op22!(r, F::mul, 12, 3, 5; F::add, 11, 11, 13);
    F::load_pair(m, r, 7, at(i7, -24));
    op22!(r, F::mul, 3, 0, 6; F::sub, 6, 11, 12);
    op2!(r, F::mul, 2, 7, 5);
    F::store_pair(m, r, 6, at(i7, -22));
    op2!(r, F::sub, 6, 3, 2);
    F::load_pair(m, r, 3, at(i7, -16));
    op2!(r, F::mul, 1, 5, 5);
    F::store_pair(m, r, 6, at(i7, -20));
    op2!(r, F::mul, 2, 1, 5);
    swap!(r, 1, 1);
    swap!(r, 1, 2);
    op2!(r, F::mul, 1, 3, 2);
    op2!(r, F::sub, 8, 5, 1);
    F::store_pair(m, r, 8, at(i7, -18));
    copy2!(r, 2, 8);
    swap!(r, 8, 2);
}

/// The shaper on the words at `i3`; leaves the drive of the following filter in `r0`.
fn shaper<F: Lane>(m: &mut Machine, r: &mut R, p: &Ptr) {
    let i3 = p.i3;
    F::load_pair(m, r, 2, at(i3, -26));
    F::load_pair(m, r, 3, at(i3, -24));
    op2!(r, F::mul, 3, 3, 2);
    F::load_pair(m, r, 1, at(i3, -20));
    op2!(r, F::add, 3, 3, 1);
    F::load_pair(m, r, 4, at(i3, -22));
    op2!(r, F::mul, 4, 4, 2);
    F::load_pair(m, r, 1, at(i3, -18));
    op2!(r, F::add, 4, 4, 1);
    F::load_pair(m, r, 2, at(i3, -12));
    op2!(r, F::pass, 2, 2, 2);
    // `if gt r4 = r3`: each lane on its own flags
    for pe in [0, 16] {
        if F::positive(r[pe + 2]) {
            r[pe + 4] = r[pe + 3];
        }
    }
    set2f(r, 3, F::constant(ONE));
    op2!(r, F::clip, 4, 4, 3);
    F::store_pair(m, r, 4, at(i3, -26));
    op2!(r, F::pass, 4, 4, 4);
    // `if lt f4 = f1 - f1`
    for pe in [0, 16] {
        if F::negative(r[pe + 4]) {
            r[pe + 4] = F::sub(r[pe + 1], r[pe + 1]);
        }
    }
    op2!(r, F::mul, 4, 4, 4);
    F::load_pair(m, r, 3, at(i3, -16));
    op2!(r, F::mul, 4, 4, 3);
    copy2!(r, 3, 4);
    swap!(r, 3, 4);
    op2!(r, F::mul, 0, 4, 8);
}

/// The filter after the shaper, with its coefficients at `i1 = i3` (broadcast).
fn after<F: Lane>(m: &mut Machine, r: &mut R, p: &Ptr) {
    let (i1, i3) = (p.i3, p.i3);
    F::load_both(m, r, 3, at(i1, 0x14));
    F::load_pair(m, r, 12, at(i3, 0x19));
    op2!(r, F::mul, 8, 0, 3);
    F::load_both(m, r, 4, at(i1, 21));
    F::load_pair(m, r, 11, at(i3, 0x1B));
    op22!(r, F::mul, 13, 0, 4; F::add, 5, 8, 12);
    F::load_both(m, r, 6, at(i1, 22));
    F::load_both(m, r, 3, at(i1, 0x17));
    op22!(r, F::mul, 12, 3, 5; F::add, 11, 11, 13);
    F::load_both(m, r, 7, at(i1, 24));
    op22!(r, F::mul, 3, 0, 6; F::sub, 6, 11, 12);
    op2!(r, F::mul, 2, 7, 5);
    F::store_pair(m, r, 6, at(i3, 25));
    op2!(r, F::sub, 6, 3, 2);
    F::load_both(m, r, 2, at(i1, 29));
    op2!(r, F::mul, 5, 2, 5);
    F::store_pair(m, r, 6, at(i3, 27));
    op2!(r, F::mul, 1, 0, 2);
    F::load_both(m, r, 2, at(i1, -3));
    op2!(r, F::sub, 0, 0, 1);
    F::load_both(m, r, 3, at(i1, -2));
    op2!(r, F::add, 0, 0, 5);
    op2!(r, F::mul, 2, 2, 3);
    op2!(r, F::mul, 2, 0, 2);
    op2!(r, F::sub, 0, 0, 2);
}

/// The B3 only middle of a frame: leaves the input of the second delay line in `r0`.
pub(super) fn mid<F: Lane>(m: &mut Machine, r: &mut R, p: &Ptr, i7: u32) {
    filters::<F>(m, r, p, i7);
    shaper::<F>(m, r, p);
    after::<F>(m, r, p);
}

#[cfg(test)]
mod tests {
    use super::super::lane::{Exact, Fast};
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn the_middle_section_is_deterministic_in_both_arithmetics() {
        fn run<F: Lane>(seed: u64) -> Machine {
            let mut m = seeded(seed);
            let p = Ptr {
                i2: 0xB_4000,
                i3: 0xB_4040,
                i10: 0xB_4080,
                i11: 0xB_40C0,
            };
            let mut r: R = [0; 32];
            mid::<F>(&mut m, &mut r, &p, 0xB_4100);
            m
        }
        assert_eq!(dm_hash(&run::<Exact>(4)), dm_hash(&run::<Exact>(4)));
        assert_ne!(dm_hash(&run::<Exact>(4)), dm_hash(&run::<Exact>(5)));
        assert_eq!(dm_hash(&run::<Fast>(4)), dm_hash(&run::<Fast>(4)));
        assert_ne!(dm_hash(&run::<Fast>(4)), dm_hash(&seeded(4)));
    }
}
