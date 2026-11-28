//! Block boundaries of a whole pass: the instruction decode the block builder works from, the
//! counter-loop ends and the block start pcs (the leaders, and the pc after every flow
//! instruction with its delay slots or after a [`Guard::Cut`] instruction).
use super::super::decode_cache::{DecodedOp, FlowOp};
use super::super::Core;
use super::guard::{guard_class, terminator, Guard};
use crate::visa::Kind;
use std::collections::{BTreeMap, BTreeSet};

impl Core {
    /// Parcels of the instruction at `pc`, its class for block building.
    pub(in crate::core) fn whole_decode(&self, pc: u32) -> (u32, DecodedOp, Kind, [u16; 3], u64) {
        let d = self.fetch(pc);
        let op = DecodedOp::from_insn(pc, &d.insn, d.w);
        (d.insn.len as u32, op, d.insn.kind, d.insn.parcels, d.w)
    }

    /// The pc `n` instructions after the one at `pc`.
    pub(super) fn whole_advance(&self, mut pc: u32, n: usize) -> u32 {
        for _ in 0..n {
            pc += self.whole_decode(pc).0;
        }
        pc
    }

    /// The last-instruction pcs of the counter loops (`DO ... UNTIL LCE`) entered by `executed`.
    /// A block ends there, so the loop-back is the block's own exit (`finish_step` in the tail).
    pub(super) fn loop_ends(&self, executed: &BTreeMap<u32, bool>) -> BTreeSet<u32> {
        executed
            .keys()
            .filter(|&&pc| !self.isa_at(pc))
            .filter_map(|&pc| match self.whole_decode(pc).1 {
                DecodedOp::Flow(FlowOp::DoUntilCounter { end, .. })
                    if executed.contains_key(&end) =>
                {
                    Some(end)
                }
                _ => None,
            })
            .collect()
    }

    /// Block start pcs for the executed pcs `executed` (pc to "reached from outside the previous
    /// instruction") plus `forced`: the leaders, and the pc after every flow instruction with its
    /// delay slots.
    pub(super) fn whole_starts(
        &self,
        executed: &BTreeMap<u32, bool>,
        forced: &[u32],
    ) -> BTreeSet<u32> {
        let mut starts: BTreeSet<u32> = forced
            .iter()
            .copied()
            .filter(|p| executed.contains_key(p))
            .collect();
        starts.extend(executed.iter().filter(|(_, &l)| l).map(|(&p, _)| p));
        for end in self.loop_ends(executed) {
            let after = end + self.whole_decode(end).0;
            if executed.contains_key(&after) {
                starts.insert(after);
            }
        }
        for &pc in executed.keys() {
            if self.isa_at(pc) {
                continue;
            }
            let (len, op, kind, _, w) = self.whole_decode(pc);
            let Some(slots) = terminator(&op).or_else(|| self.cuts_block(pc, &op, kind, w)) else {
                continue;
            };
            let after = self.whole_advance(pc + len, slots as usize);
            if executed.contains_key(&after) {
                starts.insert(after);
            }
        }
        starts
    }

    /// `Some(0)` when the instruction at `pc` ends its block because it may change guarded state
    /// ([`Guard::Cut`]); the block after it starts at the next pc.
    fn cuts_block(&self, pc: u32, op: &DecodedOp, kind: Kind, w: u64) -> Option<u32> {
        let xfer = self.whole_xfer(pc, op, w);
        (guard_class(&xfer, op, kind, w) == Guard::Cut).then_some(0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{executed, ADD};
    use crate::core::support::core_with;

    #[test]
    fn a_counter_loop_end_ends_its_block_and_leaves_the_loop_back_to_its_tail() {
        // DO (+3) UNTIL LCE, LCNTR = 4; body: one ADD at the loop end; then one more ADD
        let mut p = vec![0x0C00, 0x0480, 0x0003];
        p.extend_from_slice(&ADD);
        p.extend_from_slice(&ADD);
        let c = core_with(&p);
        let ex = executed(&c, 3);
        assert_eq!(c.loop_ends(&ex).into_iter().collect::<Vec<_>>(), [c.pc + 3]);
        let blocks = c.lower_whole_pass(&ex, &[]).unwrap();
        assert_eq!(blocks.len(), 3, "DO, the body, the code after the loop");
        let body = &blocks[1];
        assert_eq!((body.start, body.last, body.steps), (c.pc + 3, c.pc + 3, 1));
        assert!(
            body.dynamic_exit,
            "the tail sets the pc (loop-back or fall out)"
        );
    }

    #[test]
    fn starts_are_the_leaders_the_forced_pcs_and_the_pc_after_each_cut() {
        // ADD, ADD, MODE1 = 0 (a guard cut), ADD: leader at the entry, a start after the cut
        let mut p = Vec::new();
        p.extend_from_slice(&ADD);
        p.extend_from_slice(&ADD);
        p.extend_from_slice(&[0x0f74, 0x0000, 0x0000]);
        p.extend_from_slice(&ADD);
        let c = core_with(&p);
        let ex = executed(&c, 4);
        let starts = c.whole_starts(&ex, &[]);
        assert_eq!(starts.into_iter().collect::<Vec<_>>(), [c.pc, c.pc + 9]);
        // a forced pc inside the executed set is a start, one outside it is ignored
        let forced = c.whole_starts(&ex, &[c.pc + 3, 0x99]);
        assert_eq!(
            forced.into_iter().collect::<Vec<_>>(),
            [c.pc, c.pc + 3, c.pc + 9]
        );
        assert_eq!(c.whole_advance(c.pc, 2), c.pc + 6);
    }
}
