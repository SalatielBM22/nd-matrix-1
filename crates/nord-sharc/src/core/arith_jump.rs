//! A jump to the next instruction at either restricted end of an arithmetic loop body.
//!
//! The assembler restricts branches at the end of a loop (warning ea2019), and the simulator ends a
//! `DO ... UNTIL cond` loop early when such a jump, or one that is the first body instruction,
//! executes while the termination condition holds. VERIFIED on the CCES ADSP-21489 simulator by
//! `loops_measured.rs` (`branch_measured.txt`, 440 cases; `trace_measured.txt`, 60 cases, bodies of
//! 2 to 6 instructions, conditions `eq ne lt le`):
//!
//! * jump at body index 0: the loop ends at once. Nothing more of the body runs and the instruction
//!   after the loop does not execute.
//! * jump at body index `N - 2` of a loop that is not yet leaving: the loop ends after the last body
//!   instruction of this pass. VERIFIED: that instruction still runs
//!   (`gen_loops_probe.py exit`, 160 cases, `exit_measured.txt`). The ADSP-21571 behaves
//!   differently (one more pass); not modelled, unreached by the five images on SHARC+
//!   (`docs/research/sharc-assumed-forms.md`, OQ37).
//!
//! This is a rule fitted to the measurements, not a model of the fetch pipeline. Only the measured
//! shape is matched: an unconditional, non-delayed direct `JUMP` to the following instruction with
//! no `(LA)` or `(CI)` modifier. Other branches in a loop body behave as before.
use super::arith_loop::FOREVER;
use super::decode_cache::FlowOp;
use super::{Core, LoopFrame};
use crate::visa::{bits, Kind};

/// Condition code `TRUE`.
const ALWAYS: u8 = 31;

impl Core {
    /// Whether the `T8a` instruction at `pc` is the jump of the module comment.
    fn jumps_to_next(&mut self, pc: u32) -> bool {
        let d = self.fetch(pc);
        let next = pc.wrapping_add(d.insn.len.max(1) as u32);
        matches!(
            FlowOp::decode(Kind::T8a, pc, d.w),
            FlowOp::JumpDirect {
                cond: ALWAYS,
                target,
                call: false,
                delayed: false,
            } if target == next
        ) && bits(d.w, 38, 38) == 0
            && bits(d.w, 24, 24) == 0
    }

    /// Applies the module's rules after the instruction at `pc` of the body of `f`, the innermost
    /// arithmetic loop, was followed by `next`. `Some` is the pc to continue at; the loop
    /// bookkeeping of this instruction is then done.
    #[inline]
    pub(super) fn arith_loop_jump(&mut self, f: &LoopFrame, pc: u32, next: u32) -> Option<u32> {
        let first = pc == f.start && pc != f.end;
        let second_to_last = next == f.end && f.exit_in == 0;
        if !(first || second_to_last) {
            return None;
        }
        // the flags first: they are cheap and rarely true before the loop leaves, the decode is not
        let code = f.term?;
        if code == FOREVER || !self.term_holds(code) {
            return None;
        }
        self.leave_on_jump(f.end, first, pc, next)
    }

    /// [`Core::arith_loop_jump`] once position and condition match: is it the jump, and leave.
    #[cold]
    #[inline(never)]
    fn leave_on_jump(&mut self, end: u32, first: bool, pc: u32, next: u32) -> Option<u32> {
        if !self.jumps_to_next(pc) {
            return None;
        }
        if first {
            self.loops.pop();
            let after = end.wrapping_add(self.fetch(end).insn.len.max(1) as u32);
            Some(after.wrapping_add(self.fetch(after).insn.len.max(1) as u32))
        } else {
            self.loops.last_mut()?.exit_in = 1;
            Some(next)
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::support::{core_with, CODE};
    use crate::core::Core;

    /// `do (pc, ..) until <term>` over a `jump` (to the next instruction) and two `r0 = r0 - 1`, then
    /// one more `r0 = r0 - 1` and a NOP. `w0` is the upper parcel of the jump, `low` its low bits.
    fn run_jump_first(term: u16, w0: u16, low: u16, az: bool) -> Core {
        const DEC: [u16; 3] = [0x013E, 0x0002, 0xA000];
        let target = CODE + 6;
        let mut p = vec![
            0x0E00 | term << 1,
            0,
            9,
            w0,
            (target >> 16) as u16 | low,
            target as u16,
        ];
        p.extend(DEC.iter().chain(&DEC).chain(&DEC));
        p.push(0x0001);
        let mut c = core_with(&p);
        c.r[0] = 9;
        c.flags.az = az;
        for _ in 0..2 {
            c.step().expect("runs");
        }
        c
    }

    #[test]
    fn a_first_jump_leaves_the_loop_only_when_the_condition_holds() {
        let c = run_jump_first(0, 0x063E, 0, true);
        assert!(c.loops.is_empty());
        assert_eq!(c.pc, CODE + 15, "the instruction after the loop is skipped");
        let c = run_jump_first(0, 0x063E, 0, false);
        assert_eq!((c.loops.len(), c.pc), (1, CODE + 6));
    }

    #[test]
    fn a_forever_loop_is_never_left_by_a_jump() {
        let c = run_jump_first(31, 0x063E, 0, false);
        assert_eq!((c.loops.len(), c.pc), (1, CODE + 6));
    }

    /// The shapes that were not measured keep the ordinary loop bookkeeping.
    #[test]
    fn other_jump_forms_are_not_matched() {
        // IF EQ JUMP (condition 0, true here): parcel 0 without the condition bits
        let c = run_jump_first(0, 0x0600, 0, true);
        assert_eq!((c.loops.len(), c.pc), (1, CODE + 6));
        // a delayed jump (bit 26, bit 10 of parcel 1)
        let c = run_jump_first(0, 0x063E, 0x0400, true);
        assert_eq!((c.loops.len(), c.pc), (1, CODE + 6));
    }
}
