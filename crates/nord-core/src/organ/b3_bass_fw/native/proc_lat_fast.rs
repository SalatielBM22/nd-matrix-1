//! Fast mode (f64 registers, see `fastops`) of Bass processor `0x122296`, section 2: the delay line, the third dot product and the eight
//! lattice sections that walk the state table at `i0` and the coefficient words at `i1`.

use super::super::Machine;
use super::fastops::{
    ffadd, ffmul, ffpass, ffsub, ldbf, ldp_swappedf, ldpf, setf2, stp_swappedf, stpf,
};
use super::ops::{at, circ_step, cross, op2, op22, set2, w, R};
use super::proc_dot::Ptr;
use super::proc_dot_fast::chains_fast;
use super::proc_lat::{delay_taps, Delay, BASS_DELAY};

/// Delay line and third dot product of the Bass; leaves `r0`.
pub(super) fn part2_fast(m: &mut Machine, r: &mut R, p: &Ptr) {
    delay_fast(m, r, p, &BASS_DELAY);
}

/// [`super::proc_lat::delay`] on `f64`.
pub(super) fn delay_fast(m: &mut Machine, r: &mut R, p: &Ptr, d: &Delay) {
    let a = at(p.i11, d.off);
    let (i4, i5) = (m.rd(a & !1), m.rd(a | 1));
    let b6 = m.rd(at(p.i11, d.off + 2));
    let mut i6 = m.rd(at(p.i11, d.off + 4));
    ldpf(m, r, 5, i6);
    stp_swappedf(m, r, 0, i6);
    i6 = circ_step(i6, -1, b6, d.len);
    m.wr(at(p.i11, d.off + 4), i6);
    m.wr(at(p.i11, d.off + 5), i6);
    ldpf(m, r, 0, i4);
    stp_swappedf(m, r, 0, i5);
    i6 = circ_step(i6, 2, b6, d.len);
    // dot product of the delay line against the weights
    let at6 = delay_taps(i6, b6, d.len);
    let n = d.pairs as u32;
    let res = [
        chains_fast(m, |k| at6[k as usize], d.weights, n, 0),
        chains_fast(m, |k| at6[k as usize], d.weights, n, 1),
    ];
    r[0] = res[0];
    r[16] = res[1];
    cross!(r, 1, 0);
    op2!(r, ffadd, 0, 0, 1);
}

/// The two lane pair constants `r13 = 1.0`, `r14 = 1.0` with PEy zero.
fn unit(r: &mut R) {
    setf2!(r, 14, 0x3F80_0000);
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
    op2!(r, ffmul, 13, 5, 14);
    ldbf(m, r, 1, l.i1);
    l.i1 += 2;
    op2!(r, ffmul, 8, 1, 6);
    ldbf(m, r, 2, l.i1);
    l.i1 = l.i1.wrapping_sub(2);
    op22!(r, ffmul, 12, 2, 7; ffadd, 9, 8, 13);
    stpf(m, r, 2, l.i1);
    l.i1 += 2;
    op2!(r, ffadd, 2, 9, 12);
    stpf(m, r, 5, l.i6);
    l.i6 += 2;
    op2!(r, ffmul, 3, 2, 10);
    stpf(m, r, 2, l.i1);
    l.i1 += 2;
    cross!(r, 2, 3);
    op2!(r, ffadd, 5, 2, 3);
}

/// The three instruction tail that moves the state pair through the table at `i0`.
#[inline(always)]
fn t1(m: &mut Machine, r: &mut R, l: &mut Lat) {
    ldp_swappedf(m, r, 1, l.i0 + 1);
    stp_swappedf(m, r, 5, l.i0);
    l.i0 += 2;
    op2!(r, ffpass, 5, 1, 1);
    stp_swappedf(m, r, 1, l.i0);
    l.i0 += 2;
}

/// `ST r5 -> [i6]` and the tail.
#[inline(always)]
fn st_t1(m: &mut Machine, r: &mut R, l: &mut Lat) {
    stpf(m, r, 5, l.i6);
    l.i6 += 2;
    t1(m, r, l);
}

/// Lattice sections of one frame (`r0` is the running sum).
pub(super) fn lattice_fast(m: &mut Machine, r: &mut R, p: &Ptr) {
    lattice_a_fast(m, r, p, &BASS_DELAY);
    op2!(r, ffadd, 0, 0, 0);
    lattice_b_fast(m, r, p);
}

/// [`super::proc_lat::lattice_a`] on `f64`.
pub(super) fn lattice_a_fast(m: &mut Machine, r: &mut R, p: &Ptr, d: &Delay) {
    unit(r);
    let a = at(p.i11, d.off + 6);
    let (i0, i1) = (m.rd(a & !1), m.rd(a | 1));
    let mut l = Lat { i0, i1, i6: 0 };
    let mut i12 = d.lattice;
    for _ in 0..2 {
        op2!(r, ffmul, 13, 5, 14);
        ldbf(m, r, 1, l.i1);
        l.i1 += 2;
        ldpf(m, r, 3, i12);
        i12 += 2;
        op2!(r, ffmul, 8, 1, 3);
        ldbf(m, r, 2, l.i1);
        l.i1 += 2;
        ldpf(m, r, 4, i12);
        i12 += 2;
        op22!(r, ffmul, 12, 2, 4; ffadd, 9, 8, 13);
        ldpf(m, r, 3, i12);
        i12 += 2;
        stpf(m, r, 2, l.i0);
        l.i0 += 2;
        op2!(r, ffadd, 2, 9, 12);
        op2!(r, ffmul, 3, 2, 3);
        stpf(m, r, 2, l.i0);
        l.i0 += 2;
        cross!(r, 2, 3);
        op2!(r, ffadd, 5, 2, 3);
    }
    op2!(r, ffadd, 0, 0, 5);
}

/// [`super::proc_lat::lattice_b`] on `f64`.
pub(super) fn lattice_b_fast(m: &mut Machine, r: &mut R, p: &Ptr) {
    unit(r);
    let (i0, i1) = (m.rd(at(p.i11, -16) & !1), m.rd(at(p.i11, -16) | 1));
    let mut l = Lat { i0, i1, i6: 0 };
    let mut i12 = 0x9_55B0_u32;
    cross_copy5(r);
    l.i6 = 0xB_46E6;
    ldpf(m, r, 6, i12);
    i12 += 2;
    ldpf(m, r, 7, i12);
    i12 += 2;
    ldpf(m, r, 10, i12);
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
    ldpf(m, r, 1, l.i0 + 1);
    stp_swappedf(m, r, 5, l.i0);
    l.i0 += 2;
    ldpf(m, r, 2, l.i0 + 1);
    stpf(m, r, 1, l.i0);
    l.i0 += 2;
    ldp_swappedf(m, r, 5, l.i0 + 1);
    stpf(m, r, 2, l.i0);
    l.i0 += 2;
    stp_swappedf(m, r, 5, l.i0);
    l.i0 += 2;
    l.i6 += 4;
    // section 7
    sec(m, r, &mut l);
    ldpf(m, r, 1, l.i0 + 1);
    stp_swappedf(m, r, 5, l.i0);
    l.i0 += 2;
    ldp_swappedf(m, r, 5, l.i0 + 1);
    stpf(m, r, 1, l.i0);
    l.i0 += 2;
    stp_swappedf(m, r, 5, l.i0);
    l.i0 += 2;
    l.i6 += 2;
    // section 8
    sec(m, r, &mut l);
    t1(m, r, &mut l);
    stpf(m, r, 5, l.i6);
    let _ = (w as fn(u64) -> u32, ffsub as fn(u64, u64) -> u64);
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
    fn the_fast_delay_line_and_lattice_are_deterministic() {
        let run = |seed| {
            let mut m = seeded(seed);
            let p = Ptr {
                i2: 0xB_4000,
                i3: 0xB_4040,
                i10: 0xB_4080,
                i11: 0xB_40C0,
            };
            let mut r: R = [0; 32];
            part2_fast(&mut m, &mut r, &p);
            lattice_fast(&mut m, &mut r, &p);
            m
        };
        assert_eq!(dm_hash(&run(8)), dm_hash(&run(8)));
        assert_ne!(dm_hash(&run(8)), dm_hash(&run(9)));
    }
}
