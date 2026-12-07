//! Near exact lane helpers for the opt-in fast mode: float registers hold IEEE `f64` bits, so
//! the hardware does the add and multiply; a word is rounded to the firmware's 32 bit
//! significand and truncated to a stored `f32` only when it goes to memory.
//!
//! EMPIRICAL (not bit identical): over the oracle chord, 13 of 83,200 oscillator words differ, by
//! one stored ulp (`fast_oscillator_stays_within_one_stored_ulp_of_the_exact_one`); the stage
//! output differs by -106 to -131 dB RMS against the exact stage over 2000 calls
//! (`fast_mode_output_stays_close_to_the_exact_stage_over_the_chord`).

use super::super::Machine;
use super::ops::{w, R};

#[inline(always)]
fn fl(v: u64) -> f64 {
    f64::from_bits(v)
}

#[inline(always)]
pub(super) fn ffmul(a: u64, b: u64) -> u64 {
    (fl(a) * fl(b)).to_bits()
}
#[inline(always)]
pub(super) fn ffadd(a: u64, b: u64) -> u64 {
    (fl(a) + fl(b)).to_bits()
}
#[inline(always)]
pub(super) fn ffsub(a: u64, b: u64) -> u64 {
    (fl(a) - fl(b)).to_bits()
}
/// `float x by scale` (`a` holds the integer word, `b` the scale word).
#[inline(always)]
pub(super) fn ffloatby(a: u64, b: u64) -> u64 {
    let (x, s) = (w(a) as i32, w(b) as i32);
    (f64::from(x) * f64::from_bits(((1023 + i64::from(s)) as u64) << 52)).to_bits()
}

/// Stored word -> register value (a denormal reads as zero).
#[inline(always)]
pub(super) fn ld(word: u32) -> u64 {
    if word & 0x7F80_0000 == 0 {
        u64::from(word & 0x8000_0000) << 32
    } else {
        f64::from(f32::from_bits(word)).to_bits()
    }
}

/// Register value -> stored word: round to a 32 bit significand, then keep the top 24 bits.
#[inline(always)]
fn st(v: u64) -> u32 {
    let r = v.wrapping_add(1 << 20) & !((1u64 << 29) - 1);
    (f64::from_bits(r) as f32).to_bits()
}

/// Loads the float word pair at `a` into register `d` (PEx) and its twin (PEy).
#[inline(always)]
pub(super) fn ldpf(m: &Machine, r: &mut R, d: usize, a: u32) {
    let (x, y) = (m.rd(a), m.rd(a.wrapping_add(1)));
    r[d] = ld(x);
    r[16 + d] = ld(y);
}

/// Stores the float registers `s` and its twin at `a`, `a + 1`.
#[inline(always)]
pub(super) fn stpf(m: &mut Machine, r: &R, s: usize, a: u32) {
    m.wr(a, st(r[s]));
    m.wr(a.wrapping_add(1), st(r[16 + s]));
}

/// Stores two float register values.
#[inline(always)]
pub(super) fn stf2(m: &mut Machine, a: u32, x: u64, y: u64) {
    m.wr(a, st(x));
    m.wr(a.wrapping_add(1), st(y));
}

#[inline(always)]
pub(super) fn ffpass(a: u64, _b: u64) -> u64 {
    a
}

/// Loads the float word at `a` into both lanes of register `d`.
#[inline(always)]
pub(super) fn ldbf(m: &Machine, r: &mut R, d: usize, a: u32) {
    let v = ld(m.rd(a));
    r[d] = v;
    r[16 + d] = v;
}

/// Float words `a + 1`, `a` into register `d` (PEy) and its twin (PEx).
#[inline(always)]
pub(super) fn ldp_swappedf(m: &Machine, r: &mut R, d: usize, a: u32) {
    r[16 + d] = ld(m.rd(a));
    r[d] = ld(m.rd(a.wrapping_add(1)));
}

/// Stores PEy register `s` at `a` and PEx at `a + 1`.
#[inline(always)]
pub(super) fn stp_swappedf(m: &mut Machine, r: &R, s: usize, a: u32) {
    m.wr(a, st(r[16 + s]));
    m.wr(a.wrapping_add(1), st(r[s]));
}

/// `r[d]` and its twin from an `f32` bit pattern.
macro_rules! setf2 {
    ($r:ident, $d:expr, $bits:expr) => {{
        let v = $crate::organ::b3_bass_fw::native::fastops::ld($bits);
        $r[$d] = v;
        $r[16 + $d] = v;
    }};
}
pub(super) use setf2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_round_trip_and_round_to_the_stored_significand() {
        for word in [0x3F80_0000_u32, 0xBF00_0001, 0x4049_0FDB, 0, 0x8000_0000] {
            assert_eq!(
                st(ld(word)),
                word & if word & 0x7F80_0000 == 0 {
                    0x8000_0000
                } else {
                    !0
                }
            );
        }
        assert_eq!(ld(0x0000_0001), 0, "a denormal word reads as zero");
        // 1 + 2^-24 is a 32 bit significand value; the stored word keeps 24 bits: 1.0
        assert_eq!(st((1.0f64 + 2f64.powi(-24)).to_bits()), 0x3F80_0000);
        assert_eq!(f64::from_bits(ffmul(1.5f64.to_bits(), 2f64.to_bits())), 3.0);
    }
}
