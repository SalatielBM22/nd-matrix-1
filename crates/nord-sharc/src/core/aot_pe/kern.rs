//! The float kernel tier of a [`Pe`]: exact, guarded (host `f64` where provably exact) or
//! approximate (host `f32`, not bit-exact). `kern` is a constant in generated code, so the
//! choice folds away.
use super::super::aot_fast::{fast_add, fast_from_int, fast_mul};
use super::super::aot_native::{
    approx_add, approx_from_int, approx_mul, guarded_add, guarded_from_int, guarded_mul, Kern,
};
use super::super::float::Out;
use super::Pe;

impl Pe<'_> {
    #[inline(always)]
    pub(super) fn k_add(&self, a: u64, b: u64, sub: bool) -> Out {
        if self.kern == Kern::Approx {
            return approx_add(a, b, sub);
        }
        if self.kern == Kern::Guarded {
            if let Some(o) = guarded_add(a, b, sub, self.mode) {
                return o;
            }
        }
        fast_add(a, b, sub, self.mode)
    }

    #[inline(always)]
    pub(super) fn k_mul(&self, a: u64, b: u64) -> Out {
        if self.kern == Kern::Approx {
            return approx_mul(a, b);
        }
        if self.kern == Kern::Guarded {
            if let Some(o) = guarded_mul(a, b, self.mode) {
                return o;
            }
        }
        fast_mul(a, b, self.mode)
    }

    #[inline(always)]
    pub(super) fn k_from_int(&self, x: i32, scale: i32) -> Out {
        if self.kern == Kern::Approx {
            return approx_from_int(x, scale);
        }
        if self.kern == Kern::Guarded {
            if let Some(o) = guarded_from_int(x, scale) {
                return o;
            }
        }
        fast_from_int(x, scale, self.mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;

    /// `1.0 + 2.0` and `1.5 * 2.0` as 40-bit floats (the extension byte zero).
    const ONE: u64 = 0x3f80_0000 << 8;
    const TWO: u64 = 0x4000_0000 << 8;

    #[test]
    fn the_exact_and_guarded_tiers_agree_on_an_exact_sum_and_product() {
        let mut c = core_with(&[0x0001]);
        let exact = Pe::load(&mut c, false).with_kern(Kern::Exact);
        let (sum, prod, conv) = (
            exact.k_add(ONE, TWO, false),
            exact.k_mul(ONE, TWO),
            exact.k_from_int(3, 0),
        );
        assert_eq!(sum.v, 0x4040_0000 << 8, "3.0");
        assert_eq!(prod.v, TWO, "2.0");
        let guarded = Pe::load(&mut c, false).with_kern(Kern::Guarded);
        assert_eq!(guarded.k_add(ONE, TWO, false).v, sum.v);
        assert_eq!(guarded.k_mul(ONE, TWO).v, prod.v);
        assert_eq!(guarded.k_from_int(3, 0).v, conv.v);
        let approx = Pe::load(&mut c, false).with_kern(Kern::Approx);
        assert_eq!(approx.k_add(ONE, TWO, false).v >> 8, sum.v >> 8);
    }
}
