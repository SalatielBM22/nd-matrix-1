//! Generator `0x121BBE`, section 1: the two frame oscillator bank (three phase pairs, then 22
//! table lookup passes), written as equations over the register pair.
//!
//! Each frame builds three phase pairs (six words at `0xB32DA`), then runs 22 passes of two phase
//! pairs, each phase split into a table index and a fraction, interpolated between two table words
//! and written to the output stream at `i5`. The routine is software pipelined; the code keeps
//! the same register names as the interpreter so the oracle comparison reads line by line.

use super::super::Machine;
use super::ops::{
    ashift, big, circ, fadd, fdep, fext, floatby, fmul, fsub, iadd, ldb, ldp, mulfr, op2, set2,
    stp, swap, w, R,
};

/// Phase buffer (`b6`, 12 words).
const BUF: u32 = 0xB_32DA;
const BUF_LEN: u32 = 12;

/// One frame (`f` = 0 or 1) of the oscillator bank.
#[inline(always)]
fn frame(m: &mut Machine, f: u32) {
    let mut r: R = [0; 32];
    set2!(r, 15, 0xFFFF_FFE1);
    // the DM words the frame starts from
    let a = m.rd(0xB_33B8);
    r[7] = big(a);
    r[23] = big(a);
    let mut i6 = BUF;
    let mut i3 = 0x9_510A_u32;
    let mut i4 = BUF;
    let mut i12 = 0x9_5172_u32;
    let mut i5 = 0xB_32E8_u32.wrapping_add(0x68 * f);
    let i2 = 0xB_3049_u32;
    m.wr(0xB_33BA, 0x68);
    m.wr(0xB_33BB, 0x68);
    set2!(r, 10, 0x3F80_0000);
    set2!(r, 11, 0x1D9);
    set2!(r, 13, 0x646);
    // three phase pairs
    for _ in 0..3 {
        ldp(m, &mut r, 4, i3);
        i3 += 2;
        ldp(m, &mut r, 0, i12);
        i12 += 2;
        op2!(r, mulfr, 8, 0, 7);
        ldp(m, &mut r, 12, i6);
        i6 = circ(i6 + 2, BUF, BUF_LEN);
        ldp(m, &mut r, 1, i12);
        i12 += 2;
        op2!(r, mulfr, 3, 1, 7);
        op2!(r, iadd, 14, 8, 12);
        ldp(m, &mut r, 2, i6);
        i6 = circ(i6 + 2, BUF, BUF_LEN);
        op2!(r, iadd, 9, 2, 3);
        stp(m, &r, 14, i4);
        i4 += 2;
        op2!(r, fext, 0, 14, 11);
        stp(m, &r, 9, i4);
        i4 += 2;
        op2!(r, fdep, 1, 14, 13);
        let m3 = w(r[0]);
        op2!(r, fext, 2, 9, 11);
        let m4 = w(r[16]);
        op2!(r, fdep, 3, 9, 13);
        let m5 = w(r[2]);
        op2!(r, floatby, 0, 1, 15);
        let m6 = w(r[18]);
        op2!(r, floatby, 2, 3, 15);
        ldp(m, &mut r, 8, i2.wrapping_add(m3));
        op2!(r, fsub, 1, 10, 0);
        ldp(m, &mut r, 5, i2.wrapping_add(m4));
        op2!(r, fsub, 3, 10, 2);
        swap!(r, 0, 1);
        op2!(r, fmul, 8, 8, 1);
        swap!(r, 2, 3);
        op2!(r, fmul, 5, 5, 0);
        ldp(m, &mut r, 6, i2.wrapping_add(m5));
        op2!(r, fmul, 9, 3, 6);
        ldp(m, &mut r, 12, i2.wrapping_add(m6));
        op2!(r, fmul, 12, 2, 12);
        swap!(r, 5, 8);
        op2!(r, fadd, 0, 8, 5);
        swap!(r, 12, 9);
        let (x8, x6) = (fmul(r[0], r[4]), fadd(r[9], r[12]));
        let (y8, y6) = (fmul(r[16], r[20]), fadd(r[25], r[28]));
        r[8] = x8;
        r[6] = x6;
        r[24] = y8;
        r[22] = y6;
        ldp(m, &mut r, 4, i3);
        i3 += 2;
        op2!(r, fmul, 6, 6, 4);
        stp(m, &r, 8, i5);
        i5 += 2;
        stp(m, &r, 6, i5);
        i5 += 2;
    }
    let (mut i1, mut i13, mut i14) = (0xB_33C6_u32, 0x9_51DA_u32, i3);
    i12 = 0x9_517E;
    let mut i2;
    set2!(r, 11, 0x1D9);
    set2!(r, 13, 0x646);
    set2!(r, 15, 0xFFFF_FFE1);
    ldb(m, &mut r, 7, i1);
    i1 += 1;
    ldp(m, &mut r, 1, i6);
    i6 = circ(i6 + 2, BUF, BUF_LEN);
    ldp(m, &mut r, 6, i12);
    i12 += 2;
    op2!(r, iadd, 1, 1, 6);
    op2!(r, ashift, 1, 1, 7);
    op2!(r, fext, 2, 1, 11);
    ldp(m, &mut r, 10, i6);
    i6 = circ(i6 + 2, BUF, BUF_LEN);
    ldp(m, &mut r, 6, i12);
    i12 += 2;
    op2!(r, iadd, 10, 10, 6);
    let mut m3 = w(r[2]);
    op2!(r, ashift, 10, 10, 7);
    i2 = m.rd(i13);
    i13 += 1;
    let mut m4 = w(r[18]);
    op2!(r, fext, 2, 10, 11);
    let mut m5 = w(r[2]);
    op2!(r, fdep, 1, 1, 13);
    ldb(m, &mut r, 7, i1);
    i1 += 1;
    let mut m6 = w(r[18]);
    op2!(r, fdep, 10, 10, 13);
    ldp(m, &mut r, 8, i2.wrapping_add(m3));
    ldp(m, &mut r, 0, i2.wrapping_add(m4));
    op2!(r, floatby, 5, 1, 15);
    swap!(r, 0, 8);
    op2!(r, fsub, 0, 0, 8);
    ldp(m, &mut r, 9, i2.wrapping_add(m5));
    ldp(m, &mut r, 1, i2.wrapping_add(m6));
    op2!(r, fmul, 12, 0, 5);
    op2!(r, floatby, 5, 10, 15);
    swap!(r, 1, 9);
    op2!(r, fsub, 0, 1, 9);
    ldp(m, &mut r, 1, i6);
    i6 = circ(i6 + 2, BUF, BUF_LEN);
    ldp(m, &mut r, 6, i12);
    i12 += 2;
    op2!(r, iadd, 1, 1, 6);
    ldp(m, &mut r, 4, i14);
    i14 += 2;
    op2!(r, ashift, 1, 1, 7);
    ldp(m, &mut r, 3, i14);
    i14 += 2;
    for _ in 0..22 {
        op2!(r, fext, 2, 1, 11);
        ldp(m, &mut r, 10, i6);
        i6 = circ(i6 + 2, BUF, BUF_LEN);
        ldp(m, &mut r, 6, i12);
        i12 += 2;
        op2!(r, iadd, 10, 10, 6);
        m3 = w(r[2]);
        op2!(r, ashift, 10, 10, 7);
        i2 = m.rd(i13);
        i13 += 1;
        m4 = w(r[18]);
        op2!(r, fext, 2, 10, 11);
        {
            let (x12, x0) = (fmul(r[0], r[5]), fadd(r[8], r[12]));
            let (y12, y0) = (fmul(r[16], r[21]), fadd(r[24], r[28]));
            r[12] = x12;
            r[0] = x0;
            r[28] = y12;
            r[16] = y0;
        }
        m5 = w(r[2]);
        op2!(r, fdep, 1, 1, 13);
        ldb(m, &mut r, 7, i1);
        i1 += 1;
        m6 = w(r[18]);
        {
            let (x2, x12) = (fmul(r[0], r[4]), fadd(r[9], r[12]));
            let (y2, y12) = (fmul(r[16], r[20]), fadd(r[25], r[28]));
            r[2] = x2;
            r[12] = x12;
            r[18] = y2;
            r[28] = y12;
        }
        op2!(r, fdep, 10, 10, 13);
        ldp(m, &mut r, 8, i2.wrapping_add(m3));
        op2!(r, fmul, 3, 12, 3);
        ldp(m, &mut r, 0, i2.wrapping_add(m4));
        op2!(r, floatby, 5, 1, 15);
        swap!(r, 0, 8);
        op2!(r, fsub, 0, 0, 8);
        ldp(m, &mut r, 9, i2.wrapping_add(m5));
        ldp(m, &mut r, 1, i2.wrapping_add(m6));
        op2!(r, fmul, 12, 0, 5);
        op2!(r, floatby, 5, 10, 15);
        swap!(r, 1, 9);
        op2!(r, fsub, 0, 1, 9);
        ldp(m, &mut r, 1, i6);
        i6 = circ(i6 + 2, BUF, BUF_LEN);
        ldp(m, &mut r, 6, i12);
        i12 += 2;
        // an instruction reads its memory words before its own store lands
        op2!(r, iadd, 1, 1, 6);
        ldp(m, &mut r, 4, i14);
        i14 += 2;
        stp(m, &r, 2, i5);
        i5 += 2;
        op2!(r, ashift, 1, 1, 7);
        let (s0, s1) = (w(r[3]), w(r[19]));
        ldp(m, &mut r, 3, i14);
        i14 += 2;
        m.wr(i5, s0);
        m.wr(i5.wrapping_add(1), s1);
        i5 += 2;
    }
    // drain of the software pipeline
    {
        let (x12, x0) = (fmul(r[0], r[5]), fadd(r[8], r[12]));
        let (y12, y0) = (fmul(r[16], r[21]), fadd(r[24], r[28]));
        r[12] = x12;
        r[0] = x0;
        r[28] = y12;
        r[16] = y0;
    }
    {
        let (x2, x12) = (fmul(r[0], r[4]), fadd(r[9], r[12]));
        let (y2, y12) = (fmul(r[16], r[20]), fadd(r[25], r[28]));
        r[2] = x2;
        r[12] = x12;
        r[18] = y2;
        r[28] = y12;
    }
    stp(m, &r, 2, i5);
    i5 += 2;
    op2!(r, fmul, 3, 12, 3);
    stp(m, &r, 3, i5);
}

/// Both frames of the oscillator bank.
pub(super) fn osc(m: &mut Machine) {
    frame(m, 0);
    frame(m, 1);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn the_oscillator_bank_is_deterministic_and_counts_two_frames() {
        let (mut a, mut b) = (seeded(3), seeded(3));
        osc(&mut a);
        osc(&mut b);
        assert_eq!(dm_hash(&a), dm_hash(&b));
        assert_eq!(a.rd(0xB_33BA), 0x68, "word counter after the two frames");
        assert_ne!(
            dm_hash(&a),
            dm_hash(&seeded(3)),
            "it writes the frame buffers"
        );
    }
}
