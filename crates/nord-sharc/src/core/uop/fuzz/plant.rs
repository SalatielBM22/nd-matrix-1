//! Planting a wrong handler in the engine core of a scenario (the test of the tests).
//!
//! OWNER: W3-FUZZ. Split out of `scenario.rs` (P11). A wrapper from `verify::mutate`, or any other
//! wrapper, replaces the handler of one fast uop kind of the program; the mutant tests and the
//! lockstep tests ask whether the harness sees it.
use crate::core::uop::types::{Handler, UopKind};
use crate::core::uop::verify::mutate::{perturb, Mutant};
use crate::core::Core;

/// Wraps the handler of the `nth` (modulo their number) distinct fast uop kinds that `got` holds
/// in `m`. Returns the kind, or `None` when every uop is a `NOP` or `Interp` uop. Kind 0 is the
/// first in program order.
pub(super) fn plant(got: &mut Core, m: Mutant, nth: usize) -> Option<UopKind> {
    plant_with(got, nth, |h| perturb(h, m))
}

/// [`plant`] with any wrapper: replaces the handler of the chosen kind by `wrap(handler)`.
pub(super) fn plant_with(
    got: &mut Core,
    nth: usize,
    wrap: impl FnOnce(Handler) -> Handler,
) -> Option<UopKind> {
    let hot = got.uop.as_mut()?;
    let mut kinds: Vec<UopKind> = Vec::new();
    for u in hot.arena.iter().map(|u| UopKind(u.h)) {
        if u != UopKind::NOP && u != UopKind::INTERP && u != UopKind::FIN && !kinds.contains(&u) {
            kinds.push(u);
        }
    }
    let kind = *kinds.get(nth.checked_rem(kinds.len())?)?;
    let at = usize::from(kind.0);
    hot.handlers[at] = wrap(hot.handlers[at]);
    Some(kind)
}

/// Replaces the handler of `kind` by `wrap(handler)`. Returns whether the kind is registered.
pub(super) fn plant_kind(got: &mut Core, kind: u16, wrap: impl FnOnce(Handler) -> Handler) -> bool {
    let Some(h) = got
        .uop
        .as_mut()
        .and_then(|hot| hot.handlers.get_mut(usize::from(kind)))
    else {
        return false;
    };
    *h = wrap(*h);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::config::UopConfig;
    use crate::core::uop::verify::gen::{core_with_code, CODE_PC};

    const FADD: [u16; 3] = [0x013e, 0x0000, 0x1312];

    #[test]
    fn the_nth_distinct_fast_kind_is_wrapped_modulo_their_number() {
        let mut c = core_with_code(&[FADD, [0x0001, 0x0001, 0x0001]].concat());
        c.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + 6)])
            .unwrap();
        let k0 = plant(&mut c, Mutant::ResultBit, 0).expect("a fast kind");
        let k7 = plant(&mut c, Mutant::ResultBit, 7).expect("the same one: one kind only");
        assert_eq!(k0, k7);
    }

    #[test]
    fn a_kind_is_wrapped_by_its_number_and_an_unknown_one_is_refused() {
        let mut c = core_with_code(&FADD);
        assert!(!plant_kind(&mut c, 0x101, |h| h), "no engine");
        c.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + 3)])
            .unwrap();
        assert!(plant_kind(&mut c, 0x101, |h| h));
        assert!(!plant_kind(&mut c, 0xFFFF, |h| h));
    }

    #[test]
    fn a_core_with_nothing_fast_or_no_engine_plants_nothing() {
        let mut c = core_with_code(&[0x0001; 4]);
        assert_eq!(plant(&mut c, Mutant::Flag, 0), None, "no engine");
        c.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + 4)])
            .unwrap();
        assert_eq!(plant(&mut c, Mutant::Flag, 0), None, "only Interp uops");
    }
}
