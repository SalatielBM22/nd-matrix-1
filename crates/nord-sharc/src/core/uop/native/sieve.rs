//! Which census encodings lower to which uop kinds (test build only).
//!
//! OWNER: W4-NCORE. The family tests need programs made of instructions the inline emitters take;
//! the fuzz directory finds them by asking the lowering, and so does this: each instruction of
//! the committed census (`verify::gen::census_encodings`, every valid encoding the hardware
//! census measured) is armed alone and the kinds of its uops are read back. The result is cached
//! per test binary.
use crate::core::uop::config::UopConfig;
use crate::core::uop::verify::gen::{census_encodings, core_with_code, CODE_PC};
use std::sync::OnceLock;

/// One instruction and the handler kinds its translation holds (both PEy modes together).
pub(crate) struct Enc {
    pub words: &'static [u16],
    pub kinds: Vec<u16>,
}

/// The kinds of the uops that `words` lowers to, empty when it does not translate.
fn lowered(words: &[u16]) -> Vec<u16> {
    let mut c = core_with_code(words);
    let len = words.len() as u32;
    if c.enable_uop(UopConfig::default(), &[(CODE_PC, CODE_PC + len)])
        .is_err()
    {
        return Vec::new();
    }
    let Some(hot) = c.uop.as_deref() else {
        return Vec::new();
    };
    let mut k: Vec<u16> = hot.arena.iter().map(|u| u.h).collect();
    k.sort_unstable();
    k.dedup();
    k
}

/// Every census instruction with its kinds.
pub(crate) fn all() -> &'static [Enc] {
    static ALL: OnceLock<Vec<Enc>> = OnceLock::new();
    ALL.get_or_init(|| {
        census_encodings(|_, _| true)
            .into_iter()
            .map(|words| Enc {
                words,
                kinds: lowered(words),
            })
            .collect()
    })
}

/// The instructions whose uops are all accepted by `pred` (and that have at least one).
pub(crate) fn pool(pred: impl Fn(u16) -> bool) -> Vec<&'static [u16]> {
    all()
        .iter()
        .filter(|e| !e.kinds.is_empty() && e.kinds.iter().all(|k| pred(*k)))
        .map(|e| e.words)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::types::UopKind;

    #[test]
    fn the_census_holds_fixed_alu_and_move_instructions_the_lowering_takes() {
        let alu = pool(|k| UopKind(k).family() == Some(crate::core::uop::types::KindFamily::Fixed));
        let mv = pool(|k| UopKind(k).family() == Some(crate::core::uop::types::KindFamily::Move));
        assert!(alu.len() >= 10, "fixed: {}", alu.len());
        assert!(mv.len() >= 10, "moves: {}", mv.len());
    }

    #[test]
    fn an_instruction_the_lowering_declines_has_no_kinds_or_only_interp() {
        let interp = all()
            .iter()
            .filter(|e| e.kinds == [UopKind::INTERP.0])
            .count();
        assert!(interp > 0, "some census instruction stays an Interp uop");
    }
}
