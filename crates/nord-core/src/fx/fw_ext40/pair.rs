//! Two independent lanes of the arithmetic of [`Fp`] at once, for the flat reverb wrapper
//! (`fw_rvbm_flat.rs`, #691). Lane by lane, every result is the one of the single operation
//! (the sign of a zero aside: a store writes +0 for both).

use super::{Fp, E40, TIE, TIE_MASK};

/// [`Fp`] on a pair of lanes.
pub trait FpPair: Copy + Sized {
    /// [`Fp::add`] on each lane.
    fn add2(a: [Self; 2], b: [Self; 2]) -> [Self; 2];
    /// [`Fp::sub`] on each lane.
    fn sub2(a: [Self; 2], b: [Self; 2]) -> [Self; 2];
    /// [`Fp::mul`] on each lane.
    fn mul2(a: [Self; 2], b: [Self; 2]) -> [Self; 2];
}

impl FpPair for f32 {
    #[inline(always)]
    fn add2(a: [Self; 2], b: [Self; 2]) -> [Self; 2] {
        [Fp::add(a[0], b[0]), Fp::add(a[1], b[1])]
    }
    #[inline(always)]
    fn sub2(a: [Self; 2], b: [Self; 2]) -> [Self; 2] {
        [Fp::sub(a[0], b[0]), Fp::sub(a[1], b[1])]
    }
    #[inline(always)]
    fn mul2(a: [Self; 2], b: [Self; 2]) -> [Self; 2] {
        [Fp::mul(a[0], b[0]), Fp::mul(a[1], b[1])]
    }
}

/// `round_exact` without branches: the same value for every input.
#[inline(always)]
fn round_lane(x: f64) -> E40 {
    let bits = x.to_bits();
    let r = bits.wrapping_add(((1 << 20) - 1) + ((bits >> 21) & 1)) & !((1 << 21) - 1);
    let keep = 0u64.wrapping_sub(u64::from(((r >> 52) & 0x7FF) >= (1023 - 126)));
    E40(f64::from_bits(r & keep))
}

impl FpPair for E40 {
    #[inline(always)]
    fn add2(a: [Self; 2], b: [Self; 2]) -> [Self; 2] {
        // Both lanes within 20 binades (the first fast path of `add`, which also holds for two
        // zeros): one exact sum and one rounding per lane.
        let near = |x: E40, y: E40| {
            let d = ((x.0.to_bits() >> 52) & 0x7FF).wrapping_sub((y.0.to_bits() >> 52) & 0x7FF);
            d.wrapping_add(20) <= 40
        };
        if near(a[0], b[0]) & near(a[1], b[1]) {
            [round_lane(a[0].0 + b[0].0), round_lane(a[1].0 + b[1].0)]
        } else {
            [a[0].add(b[0]), a[1].add(b[1])]
        }
    }
    #[inline(always)]
    fn sub2(a: [Self; 2], b: [Self; 2]) -> [Self; 2] {
        Self::add2(a, [E40(-b[0].0), E40(-b[1].0)])
    }
    #[inline(always)]
    fn mul2(a: [Self; 2], b: [Self; 2]) -> [Self; 2] {
        let p = [a[0].0 * b[0].0, a[1].0 * b[1].0];
        // Lane by lane on a 32-bit tie, and on a NaN product: `mul` gives +0 for a zero
        // operand, also against an infinity or a NaN.
        let slow = |x: f64| x.is_nan() | (x.to_bits() & TIE_MASK == TIE);
        if slow(p[0]) | slow(p[1]) {
            [a[0].mul(b[0]), a[1].mul(b[1])]
        } else {
            [round_lane(p[0]), round_lane(p[1])]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two-lane forms equal the single ones, lane by lane and in lane order: near and far
    /// exponents, ties, zeros and results that flush.
    #[test]
    fn two_lane_operations_equal_the_single_ones_in_order() {
        let mut s = 0x2545_f491_4f6c_dd1d_u64;
        let mut next = || {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            s
        };
        let special = [
            0.0f32,
            -0.0,
            1.0,
            -1.0,
            1.0 + f32::EPSILON,
            1.5,
            3e-38,
            -3e38,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NAN,
        ];
        let value = |r: u64| -> E40 {
            let v = if r.is_multiple_of(5) {
                E40::from_word(special[(r >> 8) as usize % special.len()].to_bits())
            } else {
                let exp = 127 - 40 + (r >> 40) as u32 % 61;
                E40::from_word(((r >> 63) as u32) << 31 | exp << 23 | (r as u32 & 0x7F_FFFF))
            };
            // a product fills the 32 bits a register holds
            if r.is_multiple_of(3) {
                v.mul(E40::from_word(0x3F80_0001))
            } else {
                v
            }
        };
        let bits = |x: [E40; 2]| x.map(|v| v.to_f64().to_bits());
        for _ in 0..400_000 {
            let a = [value(next()), value(next())];
            let b = [value(next()), value(next())];
            let pair = |f: fn(E40, E40) -> E40| [f(a[0], b[0]), f(a[1], b[1])];
            // The sign of a zero is not observable: a store writes +0 for both.
            let same = |x: [E40; 2], y: [E40; 2], what: &str| {
                for k in 0..2 {
                    let zeros = x[k].to_f64() == 0.0 && y[k].to_f64() == 0.0;
                    // Nor is the sign of a NaN fixed (x86 and aarch64 differ).
                    let zeros = zeros || (x[k].to_f64().is_nan() && y[k].to_f64().is_nan());
                    assert!(zeros || bits(x)[k] == bits(y)[k], "{what} {a:?} {b:?}");
                }
            };
            same(E40::add2(a, b), pair(E40::add), "add");
            same(E40::sub2(a, b), pair(E40::sub), "sub");
            same(E40::mul2(a, b), pair(E40::mul), "mul");
        }
    }
}
