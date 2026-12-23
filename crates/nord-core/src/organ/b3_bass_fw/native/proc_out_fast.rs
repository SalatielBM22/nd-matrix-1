//! Fast mode (f64 registers, see `fastops`) of Bass processor `0x122296`, section 3: the weighted sum of the lattice states, the two output
//! biquads, the limiter and the output pair of the frame.

use super::super::Machine;
use super::fastops::{ffadd, ffmul, ffpass, ffsub, ldbf, ldpf, setf2, stp_swappedf, stpf};
use super::ops::{at, big, iadd, ldp, op2, op22, set2, stp, swap, w, R};
use super::proc_dot::Ptr;

/// One biquad of the output stage up to the second state store: `o` are the offsets (from `i2`)
/// of the two coefficient pairs, the four state words and the coefficient words; `r0` is the
/// input. The first state store goes to `st`; `r6` waits for the caller's second store.
#[inline(always)]
fn biquad(m: &mut Machine, r: &mut R, i2: u32, o: [i32; 7], st: i32) {
    ldpf(m, r, 3, at(i2, o[0]));
    ldpf(m, r, 12, at(i2, o[1]));
    op2!(r, ffmul, 8, 0, 3);
    ldpf(m, r, 4, at(i2, o[2]));
    ldpf(m, r, 11, at(i2, o[3]));
    op22!(r, ffmul, 13, 0, 4; ffadd, 5, 8, 12);
    ldpf(m, r, 6, at(i2, o[4]));
    ldpf(m, r, 3, at(i2, o[5]));
    op22!(r, ffmul, 12, 3, 5; ffadd, 11, 11, 13);
    ldpf(m, r, 7, at(i2, o[6]));
    op22!(r, ffmul, 3, 0, 6; ffsub, 6, 11, 12);
    op2!(r, ffmul, 4, 7, 5);
    stpf(m, r, 6, at(i2, st));
    op2!(r, ffsub, 6, 3, 4);
}

/// Output part of a frame: sum of the lattice states, two biquads, limiter, output pair.
pub(super) fn out_fast(m: &mut Machine, r: &mut R, p: &Ptr) {
    out_a_fast(m, r, p);
    out_b_fast(m, r, p);
}

/// [`super::proc_out::out_a`] on `f64`.
pub(super) fn out_a_fast(m: &mut Machine, r: &mut R, p: &Ptr) {
    let (i2, i3) = (p.i2, p.i3);
    let i1 = 0xC_0202_u32;
    let i6 = 0xB_46E6_u32;
    // weighted sum of the lattice states
    let mut m3 = m.rd(at(i2, 16));
    ldbf(m, r, 1, i1);
    ldpf(m, r, 2, i6.wrapping_add(m3));
    op2!(r, ffmul, 1, 1, 2);
    op2!(r, ffpass, 5, 1, 1);
    for k in 1..8_i32 {
        ldbf(m, r, 3, at(i1, 2 * k));
        ldbf(m, r, 1, at(i1, 32 - 2 * k));
        m3 = m.rd(at(i2, 16 + k));
        op2!(r, ffadd, 1, 1, 3);
        ldpf(m, r, 2, i6.wrapping_add(m3));
        op2!(r, ffmul, 1, 1, 2);
        op2!(r, ffadd, 5, 5, 1);
    }
    ldpf(m, r, 9, at(i2, 12));
    m3 = m.rd(at(i2, 24));
    ldbf(m, r, 3, at(i1, 16));
    op2!(r, ffmul, 2, 0, 9);
    ldpf(m, r, 4, i6.wrapping_add(m3));
    op2!(r, ffmul, 4, 3, 4);
    r[1] = r[0];
    r[17] = r[16];
    op2!(r, ffadd, 0, 5, 4);
    ldpf(m, r, 3, at(i2, 10));
    swap!(r, 3, 0);
    // output biquads
    biquad(m, r, i2, [-18, -8, -16, -6, -14, -12, -10], -8);
    op2!(r, ffadd, 0, 5, 2);
    stpf(m, r, 6, at(i2, -6));
    biquad(m, r, i2, [-4, 6, -2, 8, 0, 2, 4], 6);
    swap!(r, 5, 5);
    op2!(r, ffpass, 0, 5, 5);
    stpf(m, r, 6, at(i2, 8));
    stp_swappedf(m, r, 0, at(i2, 10));
    swap!(r, 5, 0);
    // limiter and tone sections on the table at i3
    let i1 = i3;
    ldbf(m, r, 3, at(i1, -32));
    ldbf(m, r, 5, at(i1, -30));
    op2!(r, ffmul, 3, 3, 5);
    ldpf(m, r, 4, at(i3, -28));
    setf2!(r, 2, 0x3F7D_70A4);
    op2!(r, ffmul, 4, 4, 2);
    op2!(r, ffmul, 2, 2, 3);
    op2!(r, ffadd, 4, 4, 3);
    op2!(r, ffsub, 4, 4, 2);
    stpf(m, r, 4, at(i3, -28));
    op2!(r, ffmul, 0, 4, 0);
    op2!(r, ffmul, 5, 4, 1);
    op2!(r, ffadd, 0, 0, 1);
    op2!(r, ffsub, 0, 0, 5);
    ldbf(m, r, 2, at(i1, -5));
    ldbf(m, r, 3, at(i1, -4));
    op2!(r, ffmul, 2, 2, 3);
    op2!(r, ffmul, 2, 0, 2);
    op2!(r, ffsub, 0, 0, 2);
}

/// [`super::proc_out::out_b`] on `f64`.
pub(super) fn out_b_fast(m: &mut Machine, r: &mut R, p: &Ptr) {
    let (i1, i3) = (p.i3, p.i3);
    setf2!(r, 1, 0x4100_0000);
    op2!(r, ffmul, 0, 0, 1);
    ldbf(m, r, 3, at(i1, 2));
    ldpf(m, r, 12, at(i3, 7));
    op2!(r, ffmul, 8, 0, 3);
    ldbf(m, r, 4, at(i1, 3));
    ldpf(m, r, 11, at(i3, 9));
    op22!(r, ffmul, 13, 0, 4; ffadd, 5, 8, 12);
    ldbf(m, r, 6, at(i1, 4));
    ldbf(m, r, 3, at(i1, 5));
    op22!(r, ffmul, 12, 3, 5; ffadd, 11, 11, 13);
    ldbf(m, r, 7, at(i1, 6));
    op22!(r, ffmul, 3, 0, 6; ffsub, 6, 11, 12);
    op2!(r, ffmul, 2, 7, 5);
    stpf(m, r, 6, at(i3, 7));
    op2!(r, ffsub, 6, 3, 2);
    ldbf(m, r, 1, at(i1, -1));
    stpf(m, r, 6, at(i3, 9));
    setf2!(r, 4, 0x3C23_D70A);
    op2!(r, ffmul, 3, 1, 4);
    ldbf(m, r, 2, i1);
    op2!(r, ffmul, 4, 2, 4);
    op2!(r, ffsub, 2, 2, 4);
    op2!(r, ffadd, 1, 2, 3);
    op2!(r, ffmul, 0, 0, 1);
    stpf(m, r, 1, i1);
    op2!(r, ffmul, 2, 5, 1);
    op2!(r, ffsub, 5, 5, 2);
    op2!(r, ffadd, 0, 0, 5);
    ldbf(m, r, 2, at(i1, -7));
    op2!(r, ffmul, 12, 2, 0);
    ldbf(m, r, 3, at(i1, -10));
    op2!(r, ffadd, 5, 12, 3);
    ldbf(m, r, 3, at(i1, -8));
    op2!(r, ffmul, 8, 5, 3);
    ldbf(m, r, 2, at(i1, -6));
    op22!(r, ffmul, 7, 2, 5; ffsub, 8, 8, 12);
    op2!(r, ffadd, 0, 0, 7);
    stpf(m, r, 8, at(i3, -10));
    ldpf(m, r, 1, at(i3, 30));
    op2!(r, ffmul, 0, 0, 1);
    // the output pair and the frame counters
    let o = m.rd(0xB_33C0);
    stpf(m, r, 0, o);
    m.wr(0xB_33C0, o.wrapping_add(2));
    m.wr(0xB_33C1, o.wrapping_add(2));
    ldp(m, r, 1, 0xB_33BA);
    set2!(r, 2, 0x68);
    op2!(r, iadd, 2, 2, 1);
    stp(m, r, 2, 0xB_33BA);
    ldp(m, r, 1, 0xB_33BC);
    set2!(r, 0, 2);
    op2!(r, iadd, 0, 0, 1);
    stp(m, r, 0, 0xB_33BC);
    let _ = (big as fn(u32) -> u64, w as fn(u64) -> u32);
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn the_fast_output_stage_writes_its_pair_and_is_deterministic() {
        let run = |seed| {
            let mut m = seeded(seed);
            let p = Ptr {
                i2: 0xB_4000,
                i3: 0xB_4040,
                i10: 0xB_4080,
                i11: 0xB_40C0,
            };
            let mut r: R = [0; 32];
            out_fast(&mut m, &mut r, &p);
            m
        };
        assert_eq!(dm_hash(&run(10)), dm_hash(&run(10)));
        assert_ne!(dm_hash(&run(10)), dm_hash(&seeded(10)));
    }
}
