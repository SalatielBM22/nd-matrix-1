//! Generator `0x121BBE`, sections 3 and 4: the two ten tap fixed point filters over the history
//! at `0xB445A`, and the output mix that combines the scanner rows into the stream words.

use super::super::f40;
use super::super::Machine;
use super::ops::{
    big, fadd, fdep_i, fext_i, floatby, fmul, fsub, iadd, iand, ldp, op2, set2, stp, stp_swapped,
    swap, w, wrapf, R,
};

/// History ring of the filters (`b2`, 84 words).
const HIST: u32 = 0xB_445A;
const HIST_LEN: u32 = 0x54;

/// Section 3: two runs of eleven multiply accumulate taps.
pub(super) fn fir(m: &mut Machine, r: &mut R) {
    // the pointer words of the filters: b12/l12/i12 and i2 (long word loads)
    let b12 = m.rd(0xB_32D2);
    let l12 = m.rd(0xB_32D4);
    let (b13, l13) = (m.rd(0xB_32D3), m.rd(0xB_32D5));
    let mut i12 = m.rd(0xB_32D6);
    let mut i13 = m.rd(0xB_32D7);
    let mut i2 = m.rd(0xB_32D0);
    set2!(r, 0, 0x80_0000);
    set2!(r, 1, 0x7F80_0000);
    let step = |m: &Machine, r: &mut R, i2: &mut u32, i12: &mut u32| {
        ldp(m, r, 2, *i2);
        *i2 = wrapf(*i2 + 2, HIST, HIST_LEN);
        ldp(m, r, 3, *i12);
        *i12 = wrapf(i12.wrapping_add(2), b12, l12);
    };
    let acc = |r: &R, mr: &[i128; 2]| -> [u64; 2] {
        [
            big(f40::mult(w(r[1]), w(r[3]), mr[0], 1, 7).1),
            big(f40::mult(w(r[17]), w(r[19]), mr[1], 1, 7).1),
        ]
    };
    let load_mr = |r: &R| -> [i128; 2] {
        [
            f40::mult(w(r[0]), w(r[2]), 0, 0, 7).0,
            f40::mult(w(r[16]), w(r[18]), 0, 0, 7).0,
        ]
    };
    for _ in 0..2 {
        step(m, r, &mut i2, &mut i12);
        let mut mr = load_mr(r);
        for _ in 0..5 {
            let o = acc(r, &mr);
            step(m, r, &mut i2, &mut i12);
            r[4] = o[0];
            r[20] = o[1];
            mr = load_mr(r);
            stp(m, r, 4, i13);
            i13 = wrapf(i13.wrapping_add(2), b13, l13);
        }
        let o = acc(r, &mr);
        r[4] = o[0];
        r[20] = o[1];
        stp(m, r, 4, i13);
        i13 = wrapf(i13.wrapping_add(2), b13, l13);
    }
    m.wr(0xB_32D0, i2);
    m.wr(0xB_32D1, i2);
    m.wr(0xB_32D6, i12);
    m.wr(0xB_32D7, i13);
    // the machine keeps l12 / l13 from the next long word load (`0xB32D8`)
    (m.b[12], m.b[13]) = (b12, b13);
    m.l[12] = m.rd(0xB_32D8);
    m.l[13] = m.rd(0xB_32D9);
}

/// Section 4: the sums of the scanner rows and the two output pairs.
pub(super) fn mix(m: &mut Machine, r: &mut R) {
    let i5 = 0xC_0202_u32;
    set2!(r, 15, 0xFFFF_FFE1);
    let i6 = m.rd(0xC_01F6);
    let i7 = m.rd(0xC_01F7);
    let at = |k: u32| i7.wrapping_add(k);
    ldp(m, r, 1, at(4));
    ldp(m, r, 3, at(2));
    op2!(r, iadd, 3, 3, 3);
    ldp(m, r, 4, at(6));
    op2!(r, iadd, 2, 1, 3);
    op2!(r, iadd, 3, 3, 4);
    stp(m, r, 2, at(4));
    stp(m, r, 3, at(6));
    set2!(r, 6, 8);
    set2!(r, 10, 0x1F);
    // comp r2, r1: AN = x < y, AZ = x == y per lane
    let lt = |a: u64, b: u64| (w(a) as i32) < (w(b) as i32);
    let run = [
        lt(r[2], r[1]) && w(r[2]) != w(r[1]),
        lt(r[18], r[17]) && w(r[18]) != w(r[17]),
    ];
    ldp(m, r, 5, at(8));
    for pe in 0..2 {
        if run[pe] {
            r[16 * pe + 5] = iadd(r[16 * pe + 5], r[16 * pe + 6]);
        }
    }
    op2!(r, iand, 5, 5, 10);
    ldp(m, r, 7, at(10));
    let run = [
        lt(r[3], r[4]) && w(r[3]) != w(r[4]),
        lt(r[19], r[20]) && w(r[19]) != w(r[20]),
    ];
    stp(m, r, 5, at(8));
    for pe in 0..2 {
        if run[pe] {
            r[16 * pe + 7] = iadd(r[16 * pe + 7], r[16 * pe + 6]);
        }
    }
    op2!(r, iand, 7, 7, 10);
    stp(m, r, 7, at(10));
    op2!(r, fext_i, 5, 2, 0);
    op2!(r, fdep_i, 6, 2, 0);
    op2!(r, floatby, 10, 6, 15);
    let (m3, m4) = (w(r[5]), w(r[21]));
    op2!(r, fext_i, 5, 3, 0);
    let (m5, m6) = (w(r[5]), w(r[21]));
    set2!(r, 7, 0x3F80_0000);
    op2!(r, fsub, 7, 7, 10);
    swap!(r, 10, 7);
    ldp(m, r, 5, i6.wrapping_add(m3));
    ldp(m, r, 6, i6.wrapping_add(m4));
    ldp(m, r, 7, i6.wrapping_add(m5));
    ldp(m, r, 8, i6.wrapping_add(m6));
    op2!(r, fmul, 5, 5, 10);
    op2!(r, fmul, 6, 6, 10);
    swap!(r, 6, 5);
    op2!(r, fadd, 5, 5, 6);
    op2!(r, fmul, 7, 7, 10);
    op2!(r, fmul, 8, 8, 10);
    swap!(r, 8, 7);
    op2!(r, fadd, 7, 7, 8);
    let (n4, n5) = (m.rd(0xC_01FE), m.rd(0xC_01FF));
    stp(m, r, 5, n4.wrapping_add(i5));
    stp_swapped(m, r, 5, n5.wrapping_add(i5));
    let (n4, n5) = (m.rd(0xC_0200), m.rd(0xC_0201));
    stp(m, r, 7, n4.wrapping_add(i5));
    stp_swapped(m, r, 7, n5.wrapping_add(i5));
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn the_filters_and_mix_are_deterministic_and_leave_the_cursor_registers() {
        let run = |seed| {
            let mut m = seeded(seed);
            let mut r: R = [0; 32];
            fir(&mut m, &mut r);
            mix(&mut m, &mut r);
            m
        };
        let (a, b) = (run(5), run(5));
        assert_eq!(dm_hash(&a), dm_hash(&b));
        assert_eq!((a.l[12], a.l[13]), (0, 0));
        assert_ne!(dm_hash(&a), dm_hash(&run(6)));
    }
}
