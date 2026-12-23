//! The B3 Bass generator `0x121BBE`, its processor `0x122296` and the B3 processor `0x121E2B` as
//! hand written Rust equations.
//!
//! The routines are fixed dataflows of 40 bit float and 32 bit integer operations over the
//! register pair (PEx, PEy). This module writes that dataflow down section by section, with the
//! 40 bit rounding of [`super::f40`] (`docs/research/organ-farfisa-bass.md` s23). The compiled
//! interpreter ([`super::fastexec`]) is the oracle: every DM word of the window and both output
//! words are equal after every call (`native::tests`).
//!
//! | Routine | Section | File |
//! |---|---|---|
//! | generator | two frame oscillator bank (3 + 22 table passes) | [`osc`] |
//! | generator | ten pass scanner over the voice records | [`scan`] |
//! | generator | two ten tap fixed point filters, output mix | [`tail`] |
//! | processor | three dot products, first biquad, delay line | [`proc_dot`] |
//! | processor | third dot product, eight lattice sections | [`proc_lat`] |
//! | processor | weighted state sum, two biquads, limiter, output | [`proc_out`] |
//! | B3 processor | ring head, footage sum mix | [`b3_head`] |
//! | B3 processor | second ring dot, biquad, percussion shaper, filter | [`b3_mid`] |
//! | B3 processor | call order; reuses the lattice, delay and output sections above | [`b3_proc`] |
//!
//! The B3 only sections are written once over [`lane::Lane`] (exact float or `f64`).
//!
//! The routines read their index registers from DM tables and nothing from the register file
//! (checked: a perturbed register file leaves the DM unchanged except the constants `m0..m10`
//! and the `l` registers, which [`ready`] checks at every call). They apply to the decoded rows
//! of the OS v1.66 image only ([`GEN_FP`], [`PROC_FP`], [`B3_FP`]); any other rows keep the
//! interpreter. Each routine is matched on its own: the B3 stage runs [`gen`] and [`proc_b3`].
//!
//! Real-time safety: no allocation, lock or I/O.

mod b3_head;
mod b3_mid;
mod b3_proc;
pub(super) mod fastops;
mod lane;
mod ops;
mod osc;
mod osc_fast;
mod proc_dot;
mod proc_dot_fast;
mod proc_lat;
mod proc_lat_fast;
mod proc_out;
mod proc_out_fast;
mod scan;
mod tail;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_b3;

use super::{Machine, Row};
use ops::R;

/// Fingerprints (FNV-1a over the little endian words) of the decoded generator and processor
/// rows the equations were derived from.
///
/// VERIFIED: OS v1.66, `fingerprint` of the rows of `BassImage::from_file`
/// (555 and 898 rows); checked by `native::tests::the_fingerprints_match_the_v166_image`.
pub(super) const GEN_FP: u64 = 0xadad_5119_d971_0a40;
pub(super) const PROC_FP: u64 = 0x466e_db10_1536_318f;
/// VERIFIED: the same for the B3 processor rows (1118 rows).
pub(super) const B3_FP: u64 = 0x237b_7b30_9a5d_c1ba;

/// FNV-1a over the words of decoded rows.
pub(super) fn fingerprint(rows: &[Row]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    for row in rows {
        for v in row {
            for b in v.to_le_bytes() {
                h = (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
            }
        }
    }
    h
}

/// Whether the generator rows are the ones [`gen`] was derived from (Bass and B3 stages).
pub(super) fn fits_gen(rows: &[Row]) -> bool {
    fingerprint(rows) == GEN_FP
}

/// Whether the processor rows are the ones [`proc`] was derived from (the Bass processor).
pub(super) fn fits_main(rows: &[Row]) -> bool {
    fingerprint(rows) == PROC_FP
}

/// Whether the processor rows are the ones [`proc_b3`] was derived from (the B3 processor).
pub(super) fn fits_b3(rows: &[Row]) -> bool {
    fingerprint(rows) == B3_FP
}

/// Register constants the equations assume at the start of a call: the modifier registers the
/// listing uses unchanged (`m0 = 0, m1 = 1, m2 = 2, m7 = -1, m8 = 0, m9 = 1, m10 = 2`) and all
/// circular buffer lengths zero.
pub(super) fn ready(m: &Machine) -> bool {
    let k = &m.m;
    k[0] == 0
        && k[1] == 1
        && k[2] == 2
        && k[7] == u32::MAX
        && k[8] == 0
        && k[9] == 1
        && k[10] == 2
        && m.l.iter().all(|&l| l == 0)
}

/// One generator call (two frames).
pub(super) fn gen(m: &mut Machine) {
    m.wr(0xB_33BA, 0);
    m.wr(0xB_33BB, 0);
    if m.native_fast {
        osc_fast::osc_fast(m);
    } else {
        osc::osc(m);
    }
    let mut r: R = [0; 32];
    scan::scan(m, &mut r);
    tail::fir(m, &mut r);
    tail::mix(m, &mut r);
    m.l[2] = 0;
    m.l[6] = 0;
}

/// Output pointer of the processor call (`I0` preset, `DM 0xC00EA`).
const OUT: u32 = super::PROC_PRESET.0;

/// The words a processor call reads and writes before its frames (Bass and B3).
fn call_setup(m: &mut Machine) -> proc_dot::Ptr {
    let base = super::PROC_PRESET.1;
    let p = proc_dot::Ptr {
        i2: m.rd(base - 32),
        i3: m.rd(base - 31),
        i10: m.rd(base - 30),
        i11: m.rd(base - 29),
    };
    m.wr(0xB_33C0, OUT);
    m.wr(0xB_33C1, OUT);
    m.wr(0xB_33BE, p.i10);
    m.wr(0xB_33BF, p.i10);
    for a in [0xB_33BA, 0xB_33BB, 0xB_33BC, 0xB_33BD] {
        m.wr(a, 0);
    }
    p
}

/// One B3 processor call (two frames).
pub(super) fn proc_b3(m: &mut Machine) {
    b3_proc::proc(m);
}

/// One Bass processor call (two frames).
pub(super) fn proc(m: &mut Machine) {
    let p = call_setup(m);
    let mut r: R = [0; 32];
    ops::set2!(r, 15, 0xFFFF_FFE1);
    for f in 0..2 {
        if m.native_fast {
            proc_dot_fast::part1_fast(m, &mut r, &p, f);
            proc_lat_fast::part2_fast(m, &mut r, &p);
            proc_lat_fast::lattice_fast(m, &mut r, &p);
            proc_out_fast::out_fast(m, &mut r, &p);
        } else {
            proc_dot::part1(m, &mut r, &p, f);
            proc_lat::part2(m, &mut r, &p);
            proc_lat::lattice(m, &mut r, &p);
            proc_out::out(m, &mut r, &p);
        }
    }
    m.l[6] = 0;
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn the_fingerprint_follows_every_word_and_ready_wants_the_listing_constants() {
        let a: Vec<Row> = vec![[1, 2, 3, 4, 5, 6, 7, 8]];
        let mut b = a.clone();
        assert_eq!(fingerprint(&a), fingerprint(&b));
        b[0][7] = 9;
        assert_ne!(fingerprint(&a), fingerprint(&b));
        assert!(!fits_gen(&a) && !fits_main(&b));
        let mut m = super::tests::seeded(1);
        assert!(ready(&m));
        m.m[0] = 1;
        assert!(!ready(&m));
    }
}
