//! The floating-point multiplier `Fn = Fx * Fy`: result, special values and the multiplier flags
//! MN, MV, MU, MI.
//!
//! VERIFIED against the CCES 2.12.1 ADSP-21489 simulator by `float_flags.rs` (every pair of 16
//! special values and 256 random pairs, in four MODE1 settings): the multiplier leaves the ALU
//! flags AZ/AV/AN/AS/AI untouched; MN is the sign of the result (also for a zero or a flushed
//! underflow, not for an invalid result); MV marks an overflow, MU a normal-by-normal product that
//! flushes to zero (a denormal or zero operand gives a plain zero), MI an invalid operation
//! (NaN operand, infinity times zero or denormal). An invalid result is 0x7FFFFFFF, except
//! infinity times zero whose result takes the sign of the product (0xFFFFFFFF when negative).
use super::float::{repack, round_pack, unpack, Class, Mode, Out, Un};

/// 40-bit invalid-operation result of the multiplier: sign cleared . VERIFIED: the
/// extension byte is all ones (ADSP-21571 simulator, read through `PX1`, `assumed_probe.py
/// --group invalid40`).
const INVALID: u64 = 0x7F_FFFF_FFFF;

fn invalid(neg: bool) -> Out {
    Out {
        v: if neg { INVALID | 1 << 39 } else { INVALID },
        mi: true,
        ..Out::default()
    }
}

/// `Fx * Fy`.
pub fn mul(a: u64, b: u64, mode: Mode) -> Out {
    let (x, y) = (unpack(a, mode.r32), unpack(b, mode.r32));
    let neg = x.neg ^ y.neg;
    match (x.class, y.class) {
        // VERIFIED (`simd_measured.rs`, 5 NaN operand pairs per element): a NaN operand gives an
        // all-ones NaN with the sign of the first NaN operand (x before y).
        (Class::Nan, _) => invalid(x.neg),
        (_, Class::Nan) => invalid(y.neg),
        (Class::Inf, Class::Zero) | (Class::Zero, Class::Inf) => invalid(neg),
        (Class::Inf, _) | (_, Class::Inf) => Out {
            v: repack(Un { neg, ..x_inf() }),
            mn: neg,
            ..Out::default()
        },
        (Class::Zero, _) | (_, Class::Zero) => Out {
            v: u64::from(neg) << 39,
            mn: neg,
            ..Out::default()
        },
        _ => {
            let o = round_pack(
                neg,
                x.exp + y.exp - 62,
                u128::from(x.man) * u128::from(y.man),
                false,
                mode,
                mode.r32,
            );
            Out {
                mn: neg,
                mv: o.av,
                mu: o.az,
                ..o
            }
        }
    }
}

/// `Fx * Fy` on the ADSP-2157x (SHARC+).
///
/// VERIFIED (ADSP-21571 simulator, group `nan` of `plus_probe_gen1.py`, replayed from
/// `plus_probe_cases.txt`: 13 x 13 special-value pairs, scalar and SIMD, 344 cases): when both
/// operands are NaN the result is the all-ones NaN, negative when either operand is negative (x
/// positive, y negative gives `FFFFFFFF`; the 21489 rule of [`mul`] takes the sign of x). One NaN
/// operand and every other case equal [`mul`].
pub fn mul_plus(a: u64, b: u64, mode: Mode) -> Out {
    let o = mul(a, b, mode);
    let (x, y) = (unpack(a, mode.r32), unpack(b, mode.r32));
    if x.class == Class::Nan && y.class == Class::Nan && (x.neg || y.neg) {
        return invalid(true);
    }
    o
}

/// Whether both operands have an all-ones exponent (NaN or infinity): the only products the
/// SHARC+ multiplier rules differently from the 21489 ([`mul_plus`]), so the engines test this
/// before they pay for the exact path.
#[inline(always)]
pub fn plus_special(a: u64, b: u64) -> bool {
    (a & b) >> 8 & 0x7F80_0000 == 0x7F80_0000
}

/// `o`, the 21489 product of `a * b` from a fast kernel, corrected to the SHARC+ rule of
/// [`mul_plus`]. Equal to `mul_plus(a, b, mode)` whenever `o == mul(a, b, mode)`.
#[inline(always)]
pub fn plus_fix(a: u64, b: u64, mode: Mode, o: Out) -> Out {
    if plus_special(a, b) {
        mul_plus(a, b, mode)
    } else {
        o
    }
}

fn x_inf() -> Un {
    Un {
        neg: false,
        class: Class::Inf,
        exp: 128,
        man: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const M: Mode = Mode {
        trunc: false,
        r32: false,
        sat: false,
    };
    fn f(x: f32) -> u64 {
        u64::from(x.to_bits()) << 8
    }

    #[test]
    fn multiplier_flags_and_invalid_results() {
        let o = mul(f(f32::INFINITY), f(-0.0), M);
        assert!(o.mi && !o.mn && o.v >> 8 == 0xFFFF_FFFF, "inf * -0 is -NaN");
        let o = mul(f(f32::NAN), f(-2.0), M);
        assert!(o.mi && o.v >> 8 == 0x7FFF_FFFF);
        let o = mul(f(3.0), f(f32::MAX), M);
        assert!(o.mv && !o.mu && !o.mn && o.v >> 8 == 0x7F80_0000);
        let o = mul(f(f32::MIN_POSITIVE), f(-f32::MIN_POSITIVE), M);
        assert!(o.mu && o.mn && o.v == 1 << 39);
        let o = mul(f(0.0), f(-1.0), M);
        assert!(o.mn && !o.mu && o.v == 1 << 39);
        assert!(
            !o.az && !o.an && !o.ai,
            "the ALU flags are not the multiplier's"
        );
    }

    #[test]
    fn plus_both_nan_takes_a_negative_sign_from_either() {
        let neg_nan = u64::from(0xFFFF_FFFFu32) << 8;
        let pos_nan = u64::from(0x7FFF_FFFFu32) << 8;
        assert_eq!(mul_plus(pos_nan, neg_nan, M).v >> 8, 0xFFFF_FFFF);
        assert_eq!(mul_plus(neg_nan, pos_nan, M).v >> 8, 0xFFFF_FFFF);
        assert_eq!(mul_plus(pos_nan, pos_nan, M).v >> 8, 0x7FFF_FFFF);
        assert_eq!(mul_plus(f(2.0), pos_nan, M).v >> 8, 0x7FFF_FFFF);
        assert_eq!(mul_plus(f(2.0), f(3.0), M).v, mul(f(2.0), f(3.0), M).v);
    }

    #[test]
    fn a_nan_operand_gives_all_ones_with_the_sign_of_the_first_nan() {
        let neg_nan = u64::from(0xFFFF_FFFFu32) << 8;
        let pos_nan = u64::from(0x7FFF_FFFFu32) << 8;
        assert_eq!(mul(f(3.0), neg_nan, M).v >> 8, 0xFFFF_FFFF);
        assert_eq!(mul(neg_nan, f(3.0), M).v >> 8, 0xFFFF_FFFF);
        assert_eq!(mul(pos_nan, neg_nan, M).v >> 8, 0x7FFF_FFFF, "x first");
        assert_eq!(mul(neg_nan, pos_nan, M).v >> 8, 0xFFFF_FFFF, "x first");
    }
}
