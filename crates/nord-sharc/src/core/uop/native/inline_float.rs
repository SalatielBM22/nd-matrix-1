//! Inline emission of the float family (`FAM_FLOAT`).
//!
//! OWNER: W5-NFLOAT. Add, subtract, multiply, average, select, compare and convert, each with a
//! static instruction-count ceiling (gates K1 and K2) and each equal to its Tier 1 handler on the
//! fuzz through `exact_diff`. Not part of this change: declines everything, so float uops stay
//! call-threaded (a call of the Tier 1 handler, which already runs the shared float kernels).
use super::emit::{Emitter, Env, Inline};
use super::FAM_FLOAT;
use crate::core::uop::types::Uop;

/// The family bit that enables this emitter in `UopConfig::families`.
pub const FAMILY: u32 = FAM_FLOAT;

/// Emitter of the inline float family.
pub(crate) struct FloatInline;

impl Emitter for FloatInline {
    fn try_emit(&mut self, _env: &mut Env<'_, '_>, _u: &Uop) -> Inline {
        Inline::No
    }
}

#[cfg(test)]
mod tests {
    use super::super::emit::tests::with_env;
    use super::*;
    use crate::core::uop::types::UopKind;

    #[test]
    fn the_emitter_declines_and_owns_the_float_bit() {
        let declined = with_env(|env| {
            let u = Uop::new(UopKind(UopKind::FLOAT_BASE), 1, 0, 0, 0);
            matches!(FloatInline.try_emit(env, &u), Inline::No)
        });
        assert!(declined);
        assert_eq!(FAMILY, 2);
    }
}
