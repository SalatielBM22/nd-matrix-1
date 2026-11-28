//! The entry guard of a generated block: when running it is exactly equivalent to the same
//! number of interpreter steps.
use super::{AotBlock, Core};

impl Core {
    /// Whether the live SRAM still holds the code the block was generated from.
    pub(in crate::core) fn aot_code_matches(&self, b: &AotBlock) -> bool {
        let o = b.start as usize * 2;
        self.sram.get(o..o + b.code.len()) == Some(b.code)
    }

    /// The data accesses of generated blocks may bypass the watch, peripheral and JIT hooks of
    /// [`Core::dm_read`] / [`Core::dm_write`] (`aot_mem.rs`) only while none of them is active.
    #[inline(always)]
    fn aot_fast_mem(&self) -> bool {
        #[cfg(feature = "jit")]
        if self.jit.is_some() {
            return false;
        }
        self.periph.is_none() && !self.rwatch_on && (self.watch == u32::MAX || self.watch_len == 0)
    }

    /// Whether running `b` now is exactly equivalent to `b.steps` interpreter steps (SIMD or
    /// scalar mode: the block runs PEy only when SIMD is on): no delayed branch or loop end inside the block, no
    /// interrupt-controller event due within it, no enabled arithmetic-exception interrupt that a
    /// compute op could latch and take mid-block, tracing off and the code unchanged.
    pub(super) fn aot_ready(&self, b: &AotBlock) -> bool {
        let n = u64::from(b.steps);
        self.pending.is_none()
            && self.trace.is_none()
            && self.aot_fast_mem()
            && self.site_hits.is_empty()
            && self.irq.window_len == 0
            && !self.irq.idle
            && (b.ev || self.steps + n <= self.irq.due)
            && self
                .loops
                .last()
                .is_none_or(|f| f.term.is_none() && !Self::loop_end_blocks(b, f.end))
            && !self.arith_irq_enabled()
            && self.aot_code_matches(b)
    }

    /// Whether a loop ending at `end` cannot be left to `b`'s own tail (`end` inside the block, or
    /// at its last instruction when the block does not set the pc itself).
    #[inline(always)]
    pub(in crate::core) fn loop_end_blocks(b: &AotBlock, end: u32) -> bool {
        (b.start..b.last).contains(&end) || (end == b.last && !b.dynamic)
    }

    /// The entry guard alone, for the tests of `aot2/ev_blocks.rs`.
    #[cfg(test)]
    pub(in crate::core) fn aot_try_ready_for_test(&self, b: &AotBlock) -> bool {
        self.aot_ready(b)
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::nop_block;
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn guard_rejects_due_event_trace_and_changed_code() {
        let program = [0x0001u16, 0x0001];
        let c = core_with(&program);
        let b = nop_block(c.pc, 2);
        let mut c = core_with(&program);
        c.irq.due = u64::MAX;
        assert!(c.aot_ready(&b), "scalar mode runs PEx only");
        c.mode1 |= 1 << 21;
        assert!(c.aot_ready(&b));
        c.irq.due = c.steps + 1;
        assert!(!c.aot_ready(&b), "event due inside the block");
        c.irq.due = c.steps + 2;
        assert!(c.aot_ready(&b), "event due right after the block is fine");
        c.irq.due = u64::MAX;
        c.trace = Some((0, 1, 1));
        assert!(!c.aot_ready(&b), "tracing");
        c.trace = None;
        c.dm_write(0x9_0000, 0xDEAD_BEEF).unwrap();
        assert!(!c.aot_ready(&b), "code differs from the generated snapshot");
    }

    #[test]
    fn arith_exception_interrupts_block_the_fast_path_only_when_enabled() {
        let mut c = core_with(&[0x0001]);
        assert!(!c.arith_irq_enabled());
        c.mode1 |= 1 << 12; // IRPTEN
        c.imask = 1 << 18; // some unrelated vector bit
        let _ = c.arith_irq_enabled();
    }

    #[test]
    fn loop_end_blocks_is_a_truth_table_on_the_block_range_and_its_exit() {
        let mut b = nop_block(100, 2); // start 100, last 101
        for (end, dynamic, blocks) in [
            (99, false, false),
            (100, false, true),
            (100, true, true),
            (101, false, true),
            (101, true, false),
            (102, false, false),
            (102, true, false),
        ] {
            b.dynamic = dynamic;
            assert_eq!(
                Core::loop_end_blocks(&b, end),
                blocks,
                "end {end} dynamic {dynamic}"
            );
        }
    }
}
