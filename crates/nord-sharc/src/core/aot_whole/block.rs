//! Lowering of one whole-pass block: native ops are gathered into PE batches, everything else
//! becomes a [`StepItem`], and the block ends at control flow, a counter-loop end or a
//! [`Guard::Cut`] instruction.
use super::super::aot_lower::{Item, Lowered, LoweredOp, MIN_BATCH};
use super::super::decode_cache::{ComputeOp, DecodedOp};
use super::guard::{guard_class, terminator, Guard};
use super::{Chk, StepItem};
use crate::core::Core;
use std::collections::{BTreeMap, BTreeSet};

/// Where an instruction sits in a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pos {
    /// Straight line: a [`Guard::Cut`] instruction ends the block.
    Plain,
    /// A delayed flow instruction: the two delay slots follow in the block.
    Flow,
    /// A delay slot.
    Slot,
}

/// A native op waiting to join a batch: its pc, the next pc and the op.
type Pending = Vec<(u32, u32, LoweredOp)>;

impl Core {
    /// Lowers the block that starts at `start`.
    pub(super) fn lower_whole_block(
        &self,
        start: u32,
        executed: &BTreeMap<u32, bool>,
        starts: &BTreeSet<u32>,
    ) -> Result<Lowered, String> {
        let (mut pc, mut code, mut items, mut steps) = (start, Vec::new(), Vec::new(), 0u32);
        let mut pending: Pending = Vec::new();
        let (mut slots_left, mut ended) = (0u32, false);
        let mut last_start = start;
        let loop_ends = self.loop_ends(executed);
        let flush = |pending: &mut Pending, items: &mut Vec<Item>| {
            if pending.len() >= MIN_BATCH {
                items.push(Item::Batch(pending.drain(..).map(|p| p.2).collect()));
            } else {
                for (pc, next, _) in pending.drain(..) {
                    items.push(self.step_item(pc, next, false, Pos::Plain));
                }
            }
        };
        loop {
            if !executed.contains_key(&pc)
                || self.isa_at(pc)
                || (pc != start && starts.contains(&pc))
            {
                break;
            }
            let (len, op, ..) = self.whole_decode(pc);
            let next = pc + len;
            for k in 0..len {
                code.push(self.parcel(pc + k));
            }
            steps += 1;
            last_start = pc;
            if slots_left > 0 {
                flush(&mut pending, &mut items);
                slots_left -= 1;
                let last = slots_left == 0;
                items.push(self.step_item(pc, next, last, Pos::Slot));
                pc = next;
                if last {
                    ended = true;
                    break;
                }
                continue;
            }
            let term = terminator(&op);
            // a counter-loop end, or a flow op without delay slots, is the block's last item
            if (term.is_none() && loop_ends.contains(&pc)) || term == Some(0) {
                flush(&mut pending, &mut items);
                items.push(self.step_item(pc, next, true, Pos::Plain));
                pc = next;
                ended = true;
                break;
            }
            if let Some(slots) = term {
                flush(&mut pending, &mut items);
                items.push(self.step_item(pc, next, false, Pos::Flow));
                (slots_left, pc) = (slots, next);
                continue;
            }
            let (_, native, _) = self.lower_insn(pc);
            match native {
                Some(n) => pending.push((pc, next, n)),
                None if matches!(op, DecodedOp::Nop) => {
                    pending.push((pc, next, LoweredOp::Compute(ComputeOp::Nop)))
                }
                None => {
                    flush(&mut pending, &mut items);
                    let item = self.step_item(pc, next, false, Pos::Plain);
                    let cut = matches!(&item, Item::Step(e) if e.last);
                    items.push(item);
                    if cut {
                        pc = next;
                        ended = true;
                        break;
                    }
                }
            }
            pc = next;
        }
        flush(&mut pending, &mut items);
        if steps == 0 {
            return Err(format!("empty block at 0x{start:x}"));
        }
        let mut at = start;
        let spans = items
            .iter()
            .map(|it| {
                let first = at;
                at = self.whole_advance(
                    at,
                    match it {
                        Item::Batch(ops) => ops.len(),
                        _ => 1,
                    },
                );
                (first, at)
            })
            .collect();
        Ok(Lowered {
            start,
            last: last_start,
            exit: pc,
            steps,
            code,
            items,
            spans,
            dynamic_exit: ended,
        })
    }

    /// The [`StepItem`] of the instruction at `pc` at position `pos` in its block. A
    /// [`Guard::Cut`] instruction in a straight line becomes the last item of the block.
    fn step_item(&self, pc: u32, next: u32, last: bool, pos: Pos) -> Item {
        let (_, op, kind, _, w) = self.whole_decode(pc);
        let xfer = self.whole_xfer(pc, &op, w);
        let class = guard_class(&xfer, &op, kind, w);
        let last = last || (pos == Pos::Plain && class == Guard::Cut);
        let chk = match (pos, class) {
            _ if last => Chk::None,
            // the pending delayed branch is expected: the two delay slots run in the block
            (Pos::Flow, _) => Chk::Pc,
            (Pos::Slot, Guard::Keep) => Chk::Pc,
            (Pos::Slot, _) => Chk::Sig,
            (Pos::Plain, Guard::Store) => Chk::Slow,
            (Pos::Plain, _) => Chk::None,
        };
        Item::Step(StepItem {
            pc,
            next,
            kind,
            xfer,
            chk,
            last,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{executed, ADD};
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn item_spans_tile_the_block_and_a_batch_spans_all_its_instructions() {
        let mut p = Vec::new();
        for _ in 0..3 {
            p.extend_from_slice(&ADD);
        }
        p.extend_from_slice(&[0x083e, 0x043f]); // JUMP (M8, I8) (DB)
        p.extend_from_slice(&[0x0001, 0x0001]);
        let c = core_with(&p);
        let ex = executed(&c, 6);
        let b = &c.lower_whole_pass(&ex, &[]).unwrap()[0];
        assert_eq!(b.spans.len(), b.items.len());
        assert_eq!(b.spans[0], (c.pc, c.pc + 9), "the batch of three ADDs");
        assert!(b.spans.windows(2).all(|w| w[0].1 == w[1].0), "contiguous");
        assert_eq!(b.spans.last().unwrap().1, b.exit);
    }

    #[test]
    fn straight_line_code_is_one_block_with_a_static_exit() {
        let mut p = Vec::new();
        for _ in 0..4 {
            p.extend_from_slice(&ADD);
        }
        let c = core_with(&p);
        let ex = executed(&c, 4);
        let blocks = c.lower_whole_pass(&ex, &[]).unwrap();
        assert_eq!(blocks.len(), 1);
        let b = &blocks[0];
        assert_eq!((b.steps, b.exit, b.dynamic_exit), (4, c.pc + 12, false));
        assert!(
            matches!(&b.items[..], [Item::Batch(ops)] if ops.len() == 4),
            "{:?}",
            b.items
        );
    }

    #[test]
    fn a_delayed_jump_keeps_its_delay_slots_out_of_batches_and_ends_the_block() {
        // 3 ADDs, JUMP (DB) +0x40, then two ADD delay slots, then one more ADD (next block)
        let mut p = Vec::new();
        for _ in 0..3 {
            p.extend_from_slice(&ADD);
        }
        p.extend_from_slice(&[0x083e, 0x043f]); // JUMP (M8, I8) (DB)
        p.extend_from_slice(&ADD);
        p.extend_from_slice(&ADD);
        p.extend_from_slice(&ADD);
        let c = core_with(&p);
        let (_, op, ..) = c.whole_decode(c.pc + 9);
        assert!(terminator(&op).is_some(), "{op:?}");
        let ex = executed(&c, 7);
        let blocks = c.lower_whole_pass(&ex, &[]).unwrap();
        let first = &blocks[0];
        assert!(first.dynamic_exit);
        assert_eq!(first.steps, 3 + 1 + terminator(&op).unwrap());
        let execs: Vec<_> = first
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Step(e) => Some(e),
                _ => None,
            })
            .collect();
        assert_eq!(execs.len() as u32, 1 + terminator(&op).unwrap());
        assert!(execs.last().unwrap().last && !execs[0].last);
        // the pending delayed branch is expected after the flow: only the pc is checked
        assert_eq!(execs[0].chk, Chk::Pc);
        assert_eq!(
            blocks.len(),
            2,
            "the pc after the delay slots starts a block"
        );
    }

    #[test]
    fn an_empty_block_is_an_error() {
        let c = core_with(&ADD);
        let ex = executed(&c, 1);
        let starts = BTreeSet::new();
        let err = c.lower_whole_block(c.pc + 0x100, &ex, &starts).unwrap_err();
        assert!(err.starts_with("empty block at 0x"), "{err}");
    }
}
