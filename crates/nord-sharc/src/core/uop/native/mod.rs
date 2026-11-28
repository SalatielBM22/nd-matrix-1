//! Tier 2: native code for the blocks of Tier 1, emitted with Cranelift (feature `uop-native`).
//!
//! OWNER: W4-NCORE (`ctx`, `emit`, `block`, `jit`, `enter`, `cache`, `helpers`, `mutant`), W4-NSVC
//! (`install`, `service`, `tv`), W5-NFLOAT (`inline_float`), W5-NMOVE (`cond`, `inline_fixed`,
//! `inline_move`, `inline_flow`), W6-NREG (`regpromo`). A block runs natively only when
//! `UopConfig::native` is set and its `Block::native` slot holds an entry (`Core::uop_native_install`,
//! or `Core::enable_uop_native` for both steps); a block without one runs in Tier 1, so any
//! uop or block the emitters decline stays exact.
//!
//! What the generated code is (`block.rs`): one function per block that is the dispatch loop of
//! `exec/dispatch.rs` unrolled. A uop is an inline body (the families of `UopConfig::families`)
//! or a call of its Tier 1 handler through a constant address; an inline body checks its
//! preconditions first and branches to that same call when one fails, with the core untouched.
//! The function returns an exit code and `enter` materializes `pc` and `steps` as the dispatch
//! loop does, so the state at every exit equals `Core::step`'s. Which families are native, the
//! guards, the counters and what is not done: `docs/specs/sharc-uop.md` section 11.
#[cfg(test)]
mod bench;
#[cfg(not(all(target_pointer_width = "64", target_endian = "little")))]
compile_error!(
    "feature `uop-native` supports 64-bit little-endian hosts only: the generated code reads \
     host memory as little-endian words and addresses `Core` fields through 64-bit pointers"
);

pub mod block;
pub mod block_exit;
pub mod cache;
pub mod call;
pub mod cond;
pub mod ctx;
#[cfg(test)]
mod diff;
#[cfg(test)]
mod diff_consts;
#[cfg(test)]
mod diff_events;
#[cfg(test)]
mod diff_exits;
#[cfg(test)]
mod diff_fixed;
#[cfg(test)]
mod diff_flow;
#[cfg(test)]
mod diff_guards;
#[cfg(test)]
mod diff_move;
pub mod emit;
pub mod enter;
pub mod helpers;
pub mod inline_fixed;
pub mod inline_float;
pub mod inline_flow;
pub mod inline_move;
pub mod install;
pub mod jit;
pub mod mutant;
#[cfg(test)]
mod probe;
pub mod regpromo;
pub mod service;
#[cfg(test)]
mod sieve;
pub mod tv;

pub use cache::NativeTable;
pub(crate) use emit::Emitter;
pub(crate) use enter::enter;

/// Call-threaded emission: each uop is a call of its Tier 1 handler.
pub const FAM_CALL: u32 = 1;
/// Inline float family (add, sub, mul, avg, select, compare, convert).
pub const FAM_FLOAT: u32 = 2;
/// Inline moves and memory.
pub const FAM_MOVE: u32 = 4;
/// Inline flow.
pub const FAM_FLOW: u32 = 8;
/// Inline fixed-point ALU.
pub const FAM_FIXED: u32 = 32;
/// Block-local register promotion.
pub const FAM_REGPROMO: u32 = 16;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_bits_are_distinct_single_bits() {
        let bits = [FAM_CALL, FAM_FLOAT, FAM_MOVE, FAM_FLOW, FAM_REGPROMO];
        assert!(bits.iter().all(|b| b.count_ones() == 1));
        assert_eq!(bits.iter().fold(0, |m, b| m | b), 31);
        assert_eq!(FAM_FIXED, 32);
    }
}
