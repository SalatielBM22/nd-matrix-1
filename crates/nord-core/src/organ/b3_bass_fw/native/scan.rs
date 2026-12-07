//! Generator `0x121BBE`, section 2: the ten pass scanner (voice records at `0x954E6`).
//!
//! Every pass takes one record (two table pointers and shift fields), reads two interpolation
//! pairs from the tone tables, scales them and accumulates into the output rows at `i6` / `i7`.
//! The code keeps the register names of the interpreter listing.

use super::super::Machine;
use super::ops::{
    ashift, big, fabs, fadd, floatby, fmul, iand, iclip, ldp, ldp_swapped, muli, op2, set2, stp,
    stp_swapped, swap, w, R,
};

/// Zeroed 12 word blocks before the scanner.
const CLEAR: [u32; 4] = [0xB_45AE, 0xB_45E8, 0xB_4622, 0xB_465C];

/// Section 2 of the generator (`r15` holds `-31`).
pub(super) fn scan(m: &mut Machine, r: &mut R) {
    for base in CLEAR {
        for k in 0..12 {
            m.wr(base + k, 0);
        }
    }
    let (mut i3, mut i12, mut i13) = (0xB_4246_u32, 0x9_54E6_u32, 0x9_559C_u32);
    set2!(r, 11, 0x7EB8_51EB);
    set2!(r, 14, 2);
    set2!(r, 15, 0xFFFF_FFE1);
    set2!(r, 1, 0);
    for _ in 0..10 {
        ldp(m, r, 4, i3);
        i3 += 2;
        ldp(m, r, 0, i13);
        let (a, b) = (big(w(r[0]).wrapping_add(1)), big(w(r[16]).wrapping_add(1)));
        r[10] = a;
        r[26] = b;
        ldp(m, r, 1, i3);
        i3 += 2;
        ldp(m, r, 12, i12);
        i12 += 2;
        op2!(r, fabs, 12, 12, 0);
        op2!(r, iclip, 2, 10, 1);
        let (i4, i5) = (m.rd(i12 & !1), m.rd(i12 | 1));
        i12 += 2;
        op2!(r, muli, 2, 2, 14);
        ldp(m, r, 6, i12);
        i12 += 2;
        op2!(r, fmul, 6, 12, 6);
        let (m3, m4) = (w(r[2]), w(r[18]));
        let (mut i4, mut i5) = (i4.wrapping_add(m3), i5.wrapping_add(m4));
        ldp(m, r, 0, i4);
        ldp(m, r, 8, i5);
        swap!(r, 8, 0);
        let (n4, n5) = (m.rd(i12 & !1), m.rd(i12 | 1));
        i12 += 2;
        op2!(r, iand, 0, 0, 4);
        stp(m, r, 6, i12.wrapping_sub(4));
        op2!(r, iand, 8, 8, 4);
        ldp(m, r, 2, i3);
        i3 += 2;
        (i4, i5) = (n4, n5);
        op2!(r, ashift, 0, 0, 2);
        op2!(r, ashift, 8, 8, 2);
        let (i6, i7) = (m.rd(i12 & !1), m.rd(i12 | 1));
        i12 += 2;
        op2!(r, floatby, 0, 0, 15);
        ldp(m, r, 1, i4);
        i4 = i4.wrapping_add(0x68);
        op2!(r, floatby, 8, 8, 15);
        ldp(m, r, 12, i4);
        op2!(r, fmul, 0, 6, 0);
        ldp(m, r, 2, i5);
        i5 = i5.wrapping_add(0x68);
        op2!(r, fmul, 8, 6, 8);
        ldp(m, r, 13, i5);
        op2!(r, iclip, 10, 10, 11);
        swap!(r, 2, 1);
        swap!(r, 13, 12);
        op2!(r, fmul, 1, 0, 1);
        ldp(m, r, 2, i6);
        op2!(r, fmul, 12, 8, 12);
        ldp(m, r, 13, i6.wrapping_add(2));
        op2!(r, fadd, 2, 2, 1);
        op2!(r, fadd, 13, 13, 12);
        stp(m, r, 2, i6);
        stp(m, r, 13, i6.wrapping_add(2));
        ldp_swapped(m, r, 2, i7);
        ldp_swapped(m, r, 13, i7.wrapping_add(2));
        op2!(r, fadd, 2, 2, 1);
        op2!(r, fadd, 13, 13, 12);
        stp(m, r, 10, i13);
        i13 += 2;
        stp_swapped(m, r, 2, i7);
        stp_swapped(m, r, 13, i7.wrapping_add(2));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn the_scanner_clears_its_blocks_first() {
        let mut m = seeded(4);
        for a in [0xB_45AE, 0xB_45E8, 0xB_4622, 0xB_465C] {
            m.wr(a, 0x1234_5678);
        }
        let mut r: R = [0; 32];
        scan(&mut m, &mut r);
        let again = {
            let mut n = seeded(4);
            for a in [0xB_45AE, 0xB_45E8, 0xB_4622, 0xB_465C] {
                n.wr(a, 0x1234_5678);
            }
            let mut r: R = [0; 32];
            scan(&mut n, &mut r);
            n
        };
        assert_eq!(dm_hash(&m), dm_hash(&again));
    }
}
