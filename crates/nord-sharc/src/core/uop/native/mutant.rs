//! Deliberately broken emission, for the tests of the tests.
//!
//! OWNER: W4-NCORE. Test builds only: a [`NMutant`] switched on for the current thread changes
//! one emission site (`on` answers true there), so the differential tests can show that each
//! check they rely on fails when the code it guards is wrong. In a normal build `on` is a
//! `const` false and every site compiles to the correct code.
//!
//! | Mutant | The planted fault |
//! |---|---|
//! | `AluCarry` | an `ADD` computes AC from the wrong half of the 33 bit sum |
//! | `AluKeepsAf` | a fixed ALU op leaves ASTAT AF set |
//! | `AluNoFxClear` | the destination register keeps its float extension byte |
//! | `AluSkipsBail` | an overflowing ADD/SUB does not take the fallback (the sticky bail) |
//! | `LoadWrongTwin` | the PEy twin of a SIMD load is read from `addr` instead of `addr + 1` |
//! | `StoreSkipsCodeGuard` | a store does not test the code-page bitmap (self-modifying code) |
//! | `StoreSkipsWatch` | a store ignores the watched address range |
//! | `LoadSkipsRwatch` | a load ignores `rwatch_on` (the read watch log) |
//! | `PostModifyIgnoresCircular` | a post-modify ignores a live circular buffer |
//! | `ModifyIgnoresCircular` | `MODIFY` / `MODIFY_IMM` ignore a live circular buffer |
//! | `SimdTwinWindowLoose` | the PEy word at `addr + 1` is not checked against the SRAM window (its pointer is clamped into the image so the mutant itself stays memory safe) |
//! | `SimdStoreTwinUnchecked` | the PEy store at `addr + 1` skips the watch, code and `RF_SMC` guards |
//! | `StoreSkipsNwRange` | a store ignores the decode-cache extent `sram_code_nw_lo..=hi` |
//! | `StoreNwRangeLoOpen` | the decode-cache extent leaves out `sram_code_nw_lo` itself |
//! | `StoreNwRangeHiOpen` | the decode-cache extent leaves out `sram_code_nw_hi` itself |
//! | `StoreSkipsPageBit` | a store ignores the marked-code-page bitmap |
//! | `StoreSkipsSmcFlag` | a store ignores `RF_SMC` already set |
//! | `LeIgnoresAlusat` | the LE condition ignores `MODE1.ALUSAT` |
//! | `JumpTarget` | a taken jump writes `target + 1` |
//! | `JumpIgnoresLoop` | a jump skips the loop/delay quiet test |
//! | `DoneOffByOne` | the steps accounted at an exit are one too many |
//! | `SkipRoomCheck` | the block does not re-check the room after a handler call |
//! | `CondInverted` | a conditional jump inverts its condition |

/// One planted fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NMutant {
    AluCarry,
    AluKeepsAf,
    AluNoFxClear,
    AluSkipsBail,
    LoadWrongTwin,
    StoreSkipsCodeGuard,
    StoreSkipsWatch,
    LoadSkipsRwatch,
    PostModifyIgnoresCircular,
    ModifyIgnoresCircular,
    SimdTwinWindowLoose,
    SimdStoreTwinUnchecked,
    StoreSkipsNwRange,
    StoreNwRangeLoOpen,
    StoreNwRangeHiOpen,
    StoreSkipsPageBit,
    StoreSkipsSmcFlag,
    LeIgnoresAlusat,
    JumpTarget,
    JumpIgnoresLoop,
    DoneOffByOne,
    SkipRoomCheck,
    CondInverted,
}

impl NMutant {
    /// Every class.
    pub const ALL: [NMutant; 23] = [
        NMutant::AluCarry,
        NMutant::AluKeepsAf,
        NMutant::AluNoFxClear,
        NMutant::AluSkipsBail,
        NMutant::LoadWrongTwin,
        NMutant::StoreSkipsCodeGuard,
        NMutant::StoreSkipsWatch,
        NMutant::LoadSkipsRwatch,
        NMutant::PostModifyIgnoresCircular,
        NMutant::ModifyIgnoresCircular,
        NMutant::SimdTwinWindowLoose,
        NMutant::SimdStoreTwinUnchecked,
        NMutant::StoreSkipsNwRange,
        NMutant::StoreNwRangeLoOpen,
        NMutant::StoreNwRangeHiOpen,
        NMutant::StoreSkipsPageBit,
        NMutant::StoreSkipsSmcFlag,
        NMutant::LeIgnoresAlusat,
        NMutant::JumpTarget,
        NMutant::JumpIgnoresLoop,
        NMutant::DoneOffByOne,
        NMutant::SkipRoomCheck,
        NMutant::CondInverted,
    ];
}

#[cfg(test)]
thread_local! {
    static ACTIVE: std::cell::Cell<Option<NMutant>> = const { std::cell::Cell::new(None) };
}

/// Whether mutant `m` is switched on for this thread.
#[cfg(test)]
pub fn on(m: NMutant) -> bool {
    ACTIVE.with(|a| a.get() == Some(m))
}

/// Whether mutant `m` is switched on: never, outside the test build.
#[cfg(not(test))]
pub const fn on(_m: NMutant) -> bool {
    false
}

/// Runs `f` with `m` switched on for this thread, and restores the previous state.
#[cfg(test)]
pub fn with<R>(m: NMutant, f: impl FnOnce() -> R) -> R {
    let old = ACTIVE.with(|a| a.replace(Some(m)));
    let r = f();
    ACTIVE.with(|a| a.set(old));
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mutant_is_on_only_inside_with_and_only_for_its_own_class() {
        assert!(NMutant::ALL.iter().all(|m| !on(*m)));
        with(NMutant::AluCarry, || {
            assert!(on(NMutant::AluCarry) && !on(NMutant::JumpTarget));
        });
        assert!(!on(NMutant::AluCarry));
    }

    #[test]
    fn the_class_list_has_no_duplicates() {
        let mut v = NMutant::ALL.to_vec();
        v.dedup();
        assert_eq!(v.len(), 23);
        for (i, a) in NMutant::ALL.iter().enumerate() {
            assert!(NMutant::ALL[i + 1..].iter().all(|b| a != b));
        }
    }
}
