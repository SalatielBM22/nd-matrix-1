//! Guard classes of the whole-pass blocks: which instructions may change the state the block
//! guard assumed constant ([`Guard`]), which of them end a block with their delay slots
//! ([`terminator`]) and the lowered memory transfer of an instruction ([`Core::whole_xfer`]).
use super::super::aot_mem::MemXfer;
use super::super::decode_cache::{DecodedOp, FlowOp, MoveOp};
use super::super::Core;
use crate::visa::{bits, Kind};

/// Delay slots of a delayed branch (`branch.rs::DELAY_SLOTS`).
const DELAY_SLOTS: u32 = 2;

/// How an instruction relates to the state the block guard assumed constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Guard {
    /// Cannot change it.
    Keep,
    /// A store: changes it only when it leaves the internal SRAM.
    Store,
    /// May change it (system register write, bit operation on a system register, ...): the
    /// block ends after the instruction and the dispatcher re-enters (and re-checks the guard).
    Cut,
}

/// Whether an executed instruction may change state the block's guard assumed constant.
fn may_change_guard(op: &DecodedOp, kind: Kind, w: u64) -> bool {
    match op {
        DecodedOp::Nop | DecodedOp::ComputeCond { .. } | DecodedOp::ComputeBoth { .. } => false,
        DecodedOp::ModifyImm | DecodedOp::ShiftImm => false,
        DecodedOp::Move(MoveOp::LoadImm { ureg, .. }) => *ureg >= 0x60,
        DecodedOp::Move(MoveOp::RegMove { dst, .. }) => *dst >= 0x60,
        DecodedOp::Move(MoveOp::RegSwap { .. }) => false,
        DecodedOp::Move(MoveOp::DirectMem { write, ureg, .. }) => *write || *ureg >= 0x60,
        DecodedOp::Move(MoveOp::DagMem { write, ureg, .. }) => *write || *ureg >= 0x60,
        DecodedOp::Move(MoveOp::Other) => match kind {
            // loads into a register file below the system registers cannot change the guard
            Kind::T4a | Kind::T4b => bits(w, 39, 39) == 1 || bits(w, 26, 23) >= 0x60,
            Kind::T15a => bits(w, 40, 40) == 1 || bits(w, 38, 32) >= 0x60,
            Kind::T15b => bits(w, 40, 40) == 1 || bits(w, 29, 23) >= 0x60,
            Kind::T7a | Kind::T7b => false,
            _ => true,
        },
        _ => true,
    }
}

/// The [`Guard`] class of an instruction.
pub(super) fn guard_class(xfer: &Option<MemXfer>, op: &DecodedOp, kind: Kind, w: u64) -> Guard {
    match xfer {
        Some(x) if x.is_store() => Guard::Store,
        Some(x) if x.may_change_guard() => Guard::Cut,
        Some(_) => Guard::Keep,
        None if may_change_guard(op, kind, w) => Guard::Cut,
        None => Guard::Keep,
    }
}

/// Delay slots a block must keep out of native batches after this op, and whether it ends the
/// block (its pc is not the fall-through pc).
pub(super) fn terminator(op: &DecodedOp) -> Option<u32> {
    match op {
        DecodedOp::Flow(FlowOp::JumpDirect { delayed, .. })
        | DecodedOp::Flow(FlowOp::JumpIndirect { delayed, .. })
        | DecodedOp::Flow(FlowOp::Return { delayed, .. }) => {
            Some(if *delayed { DELAY_SLOTS } else { 0 })
        }
        DecodedOp::Flow(FlowOp::DoUntilCounter { .. })
        | DecodedOp::DoUntil
        | DecodedOp::Type25
        | DecodedOp::StackOp
        | DecodedOp::Idle => Some(0),
        _ => None,
    }
}

impl Core {
    /// The lowered memory transfer of the instruction at `pc` (decoded as `op`, word `w`), when
    /// `aot_mem.rs` lowers its form.
    pub(super) fn whole_xfer(&self, pc: u32, op: &DecodedOp, w: u64) -> Option<MemXfer> {
        let d = self.fetch(pc);
        MemXfer::from_insn(&d.insn, w).or_else(|| MemXfer::from_decoded(op, w))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::aot_lower::Item;
    use super::super::support::{executed, ADD};
    use super::super::Chk;
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn a_system_register_write_ends_its_block_and_a_store_only_checks_a_slow_access() {
        let store = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4) | 0x20; // DM(I2, M2) = R0
        let mut p = Vec::new();
        p.extend_from_slice(&ADD);
        p.push(store);
        p.extend_from_slice(&[0x0f74, 0x0000, 0x0000]); // MODE1 = 0
        p.extend_from_slice(&ADD);
        let c = core_with(&p);
        let ex = executed(&c, 4);
        let blocks = c.lower_whole_pass(&ex, &[]).unwrap();
        assert_eq!(
            blocks.len(),
            2,
            "the pc after the MODE1 write starts a block"
        );
        let first = &blocks[0];
        assert_eq!((first.steps, first.dynamic_exit), (3, true));
        let steps: Vec<_> = first
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Step(e) => Some(e),
                _ => None,
            })
            .collect();
        assert_eq!(steps.len(), 3);
        assert_eq!(
            steps[1].chk,
            Chk::Slow,
            "store: checked only after a slow access"
        );
        assert!(
            steps[2].last && steps[2].chk == Chk::None,
            "MODE1 write ends the block"
        );
    }

    #[test]
    fn guard_classes_and_terminators_of_the_basic_forms() {
        let store = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4) | 0x20; // DM(I2, M2) = R0
        let load = store & !0x20;
        let class = |parcels: &[u16]| {
            let c = core_with(parcels);
            let (_, op, kind, _, w) = c.whole_decode(c.pc);
            let xfer = c.whole_xfer(c.pc, &op, w);
            (guard_class(&xfer, &op, kind, w), terminator(&op))
        };
        assert_eq!(class(&ADD), (Guard::Keep, None));
        assert_eq!(class(&[0x0001]), (Guard::Keep, None), "NOP");
        assert_eq!(class(&[load]), (Guard::Keep, None));
        assert_eq!(class(&[store]), (Guard::Store, None));
        assert_eq!(class(&[0x0f74, 0x0000, 0x0000]).0, Guard::Cut, "MODE1 = 0");
        assert_eq!(class(&[0x083e, 0x043f]).1, Some(DELAY_SLOTS), "JUMP (DB)");
    }
}
