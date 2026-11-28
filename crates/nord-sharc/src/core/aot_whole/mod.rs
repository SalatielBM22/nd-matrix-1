//! Whole-pass AOT lowering (bean `ns4-lle3`, D118): the code a pass executes is cut into basic
//! blocks that end at control flow, and every instruction of a block becomes either a PE-batched
//! native op (`aot_lower.rs`) or an [`ExecItem`]: the interpreter's own execution of that one
//! instruction, built from constants (`CachedInsn::aot`) and inlined, so the decode, the
//! decoded-op `match` and the bit-field extractions fold away at compile time while the semantics
//! stay the interpreter's source code, not a second copy of it.
//!
//! A block ends after a flow instruction (and its two delay slots), a `DO`, an `IDLE` or a stack
//! operation (the dispatcher re-enters by the new pc), or falls into the next block leader.
//! Instructions in the delay slots never join a native batch (the branch lands after the last
//! one). Anything not in the executed set, or in ISA mode, ends a block and runs on the
//! interpreter.
//!
//! The block runner is `aot_hot.rs`'s (`Core::run_aot`): entry bitmap, guard, code-snapshot
//! check, and after an item that can change guarded state the signature check of `aot_glue.rs`.
use super::aot_lower::{AotTier, Lowered};
use super::aot_mem::MemXfer;
use super::Core;
use crate::visa::Kind;
use std::collections::BTreeMap;

mod block;
#[cfg(test)]
mod golden;
mod guard;
mod starts;
#[cfg(test)]
mod support;

/// What a block re-checks after an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Chk {
    /// Nothing: the item cannot leave the straight line or change guarded state.
    None,
    /// The pc is the next instruction (inside delay slots, where the pending branch lands).
    Pc,
    /// The pc is the next instruction and the guard signature of `aot_glue.rs` is unchanged
    /// (the item may write the interrupt controller, the mode bits, the code or the stacks).
    Sig,
    /// A store through the data bus: the signature is re-checked only when the access left the
    /// internal SRAM (`Core::aot_slow`), because a store to SRAM cannot change guarded state.
    /// A store into the code of the running block is not an exit: self-modified SRAM code is only
    /// seen at the next block entry (`aot_code_matches`). ASSUMED not to happen inside one block
    /// (the 1:1 diff on ORG Core2 holds); a block that rewrites its own later steps would run the
    /// stale lowered code until it ends.
    Slow,
}

/// One instruction of a whole-pass block that is not a native batch op: a lowered memory transfer
/// (`aot_mem.rs`) or one interpreter step (`Core::step`, out of line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct StepItem {
    pub pc: u32,
    pub next: u32,
    pub kind: Kind,
    pub xfer: Option<MemXfer>,
    pub chk: Chk,
    /// The block ends here: the item set the pc (flow, loop setup, last delay slot).
    pub last: bool,
}

impl Core {
    /// Lowers every block of the executed set (see [`Core::whole_starts`]).
    pub(super) fn lower_whole_pass(
        &self,
        executed: &BTreeMap<u32, bool>,
        forced: &[u32],
    ) -> Result<Vec<Lowered>, String> {
        let starts = self.whole_starts(executed, forced);
        starts
            .iter()
            .map(|&s| self.lower_whole_block(s, executed, &starts))
            .collect()
    }

    /// Rust source of the whole-pass AOT module for the executed pcs `executed`.
    pub fn emit_whole_pass_rust(
        &self,
        executed: &BTreeMap<u32, bool>,
        forced: &[u32],
        tier: AotTier,
    ) -> Result<String, String> {
        self.emit_whole_pass_rust_ev(executed, forced, tier, false)
    }

    /// [`Core::emit_whole_pass_rust`]; `ev` makes the blocks event-aware (`aot2/events.rs`): a
    /// timer or interrupt event due inside a block no longer refuses it.
    pub fn emit_whole_pass_rust_ev(
        &self,
        executed: &BTreeMap<u32, bool>,
        forced: &[u32],
        tier: AotTier,
        ev: bool,
    ) -> Result<String, String> {
        let blocks = self.lower_whole_pass(executed, forced)?;
        Ok(super::aot_emit::emit_module(&blocks, tier, ev))
    }
}

#[cfg(test)]
mod tests {
    use super::support::{executed, ADD};
    use crate::core::aot_lower::{AotTier, Item};
    use crate::core::support::core_with;

    #[test]
    fn the_v1_text_is_the_event_unaware_form_and_a_lowering_error_is_an_error() {
        let c = core_with(&[ADD, ADD, ADD].concat());
        let ex = executed(&c, 3);
        let text = c.emit_whole_pass_rust(&ex, &[], AotTier::Pe).unwrap();
        assert_eq!(
            text,
            c.emit_whole_pass_rust_ev(&ex, &[], AotTier::Pe, false)
                .unwrap()
        );
        let blocks = c.lower_whole_pass(&ex, &[]).unwrap();
        assert!(matches!(&blocks[0].items[..], [Item::Batch(ops)] if ops.len() == 3));
        // an executed set with a pc outside the loaded code lowers to nothing to emit
        assert_eq!(
            c.lower_whole_pass(&Default::default(), &[]).unwrap().len(),
            0
        );
    }
}
