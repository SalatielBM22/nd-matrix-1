//! Bass processor `0x122296`, section 2: the delay line, the third dot product and the eight
//! lattice sections that walk the state table at `i0` and the coefficient words at `i1`.

use super::super::Machine;
use super::ops::{
    at, circ_step, cross, fadd, fmul, fpass, fsub, ldb, ldp, ldp_swapped, op2, op22, set2, stp,
    stp_swapped, w, R,
};
use super::proc_dot::{chains, Ptr};

/// Delay line and third dot product; leaves `r0`.
pub(super) fn part2(m: &mut Machine, r: &mut R, p: &Ptr) {
    let a = at(p.i11, -32);
    let (i4, i5) = (m.rd(a & !1), m.rd(a | 1));
    let b6 = m.rd(at(p.i11, -30));
    let mut i6 = m.rd(at(p.i11, -28));
    const LEN: u32 = 0x21;
    let i12 = 0x9_5471_u32;
    ldp(m, r, 5, i6);
    stp_swapped(m, r, 0, i6);
    i6 = circ_step(i6, -1, b6, LEN);
    m.wr(at(p.i11, -28), i6);
    m.wr(at(p.i11, -27), i6);
    ldp(m, r, 0, i4);
    stp_swapped(m, r, 0, i5);
    i6 = circ_step(i6, 2, b6, LEN);
    // third dot product: 16 pairs of the delay line against the weights at `i12`
    let mut at6 = [0u32; 16];
    for a in &mut at6 {
        *a = i6;
        i6 = circ_step(i6, 2, b6, LEN);
    }
    let res = [
        chains(m, |k| at6[k as usize], i12, 16, 0),
        chains(m, |k| at6[k as usize], i12, 16, 1),
    ];
    r[0] = res[0];
    r[16] = res[1];
    cross!(r, 1, 0);
    op2!(r, fadd, 0, 0, 1);
}

/// The two lane pair constants `r13 = 1.0`, `r14 = 1.0` with PEy zero.
fn unit(r: &mut R) {
    set2!(r, 14, 0x3F80_0000);
    set2!(r, 13, 0);
    r.swap(13, 16 + 14);
}

/// State pointers of the lattice sections.
struct Lat {
    i0: u32,
    i1: u32,
    i6: u32,
}

/// First eight instructions of a section: the multiply chain and the coefficient reads.
#[inline(always)]
fn sec(m: &mut Machine, r: &mut R, l: &mut Lat) {
    op2!(r, fmul, 13, 5, 14);
    ldb(m, r, 1, l.i1);
    l.i1 += 2;
    op2!(r, fmul, 8, 1, 6);
    ldb(m, r, 2, l.i1);
    l.i1 = l.i1.wrapping_sub(2);
    op22!(r, fmul, 12, 2, 7; fadd, 9, 8, 13);
    stp(m, r, 2, l.i1);
    l.i1 += 2;
    op2!(r, fadd, 2, 9, 12);
    stp(m, r, 5, l.i6);
    l.i6 += 2;
    op2!(r, fmul, 3, 2, 10);
    stp(m, r, 2, l.i1);
    l.i1 += 2;
    cross!(r, 2, 3);
    op2!(r, fadd, 5, 2, 3);
}

/// The three instruction tail that moves the state pair through the table at `i0`.
#[inline(always)]
fn t1(m: &mut Machine, r: &mut R, l: &mut Lat) {
    ldp_swapped(m, r, 1, l.i0 + 1);
    stp_swapped(m, r, 5, l.i0);
    l.i0 += 2;
    op2!(r, fpass, 5, 1, 1);
    stp_swapped(m, r, 1, l.i0);
    l.i0 += 2;
}

/// `ST r5 -> [i6]` and the tail.
#[inline(always)]
fn st_t1(m: &mut Machine, r: &mut R, l: &mut Lat) {
    stp(m, r, 5, l.i6);
    l.i6 += 2;
    t1(m, r, l);
}

/// Lattice sections of one frame (`r0` is the running sum).
pub(super) fn lattice(m: &mut Machine, r: &mut R, p: &Ptr) {
    unit(r);
    let (i0, i1) = (m.rd(at(p.i11, -26) & !1), m.rd(at(p.i11, -26) | 1));
    let mut l = Lat { i0, i1, i6: 0 };
    let mut i12 = 0x9_5491_u32;
    for _ in 0..2 {
        op2!(r, fmul, 13, 5, 14);
        ldb(m, r, 1, l.i1);
        l.i1 += 2;
        ldp(m, r, 3, i12);
        i12 += 2;
        op2!(r, fmul, 8, 1, 3);
        ldb(m, r, 2, l.i1);
        l.i1 += 2;
        ldp(m, r, 4, i12);
        i12 += 2;
        op22!(r, fmul, 12, 2, 4; fadd, 9, 8, 13);
        ldp(m, r, 3, i12);
        i12 += 2;
        stp(m, r, 2, l.i0);
        l.i0 += 2;
        op2!(r, fadd, 2, 9, 12);
        op2!(r, fmul, 3, 2, 3);
        stp(m, r, 2, l.i0);
        l.i0 += 2;
        cross!(r, 2, 3);
        op2!(r, fadd, 5, 2, 3);
    }
    op2!(r, fadd, 0, 0, 5);
    op2!(r, fadd, 0, 0, 0);
    unit(r);
    let (i0, i1) = (m.rd(at(p.i11, -16) & !1), m.rd(at(p.i11, -16) | 1));
    l.i0 = i0;
    l.i1 = i1;
    i12 = 0x9_55B0;
    cross_copy5(r);
    l.i6 = 0xB_46E6;
    ldp(m, r, 6, i12);
    i12 += 2;
    ldp(m, r, 7, i12);
    i12 += 2;
    ldp(m, r, 10, i12);
    let _ = i12;
    // sections 1 to 4 use the generic pair of loads: the coefficient pair of a section
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    for _ in 0..3 {
        st_t1(m, r, &mut l);
    }
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    for _ in 0..2 {
        st_t1(m, r, &mut l);
    }
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    for _ in 0..2 {
        st_t1(m, r, &mut l);
    }
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    // section 6
    sec(m, r, &mut l);
    ldp(m, r, 1, l.i0 + 1);
    stp_swapped(m, r, 5, l.i0);
    l.i0 += 2;
    ldp(m, r, 2, l.i0 + 1);
    stp(m, r, 1, l.i0);
    l.i0 += 2;
    ldp_swapped(m, r, 5, l.i0 + 1);
    stp(m, r, 2, l.i0);
    l.i0 += 2;
    stp_swapped(m, r, 5, l.i0);
    l.i0 += 2;
    l.i6 += 4;
    // section 7
    sec(m, r, &mut l);
    ldp(m, r, 1, l.i0 + 1);
    stp_swapped(m, r, 5, l.i0);
    l.i0 += 2;
    ldp_swapped(m, r, 5, l.i0 + 1);
    stp(m, r, 1, l.i0);
    l.i0 += 2;
    stp_swapped(m, r, 5, l.i0);
    l.i0 += 2;
    l.i6 += 2;
    // section 8
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    stp(m, r, 5, l.i6);
    let _ = (
        w as fn(u64) -> u32,
        fsub as fn(u64, u64) -> u64,
        ldp_swapped as fn(&Machine, &mut R, usize, u32),
    );
}

/// `D r5 = r0` (both lanes).
fn cross_copy5(r: &mut R) {
    r[5] = r[0];
    r[21] = r[16];
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn the_delay_line_and_lattice_are_deterministic() {
        let run = |seed| {
            let mut m = seeded(seed);
            let p = super::super::proc_dot::Ptr {
                i2: 0xB_4000,
                i3: 0xB_4040,
                i10: 0xB_4080,
                i11: 0xB_40C0,
            };
            let mut r: R = [0; 32];
            part2(&mut m, &mut r, &p);
            lattice(&mut m, &mut r, &p);
            m
        };
        assert_eq!(dm_hash(&run(8)), dm_hash(&run(8)));
        assert_ne!(dm_hash(&run(8)), dm_hash(&run(9)));
    }
}
