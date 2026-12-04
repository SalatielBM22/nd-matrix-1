//! The block hook: the per-step entry test, the guarded call of a generated block with its
//! bookkeeping, and [`Core::run_aot`].
use super::super::aot_prof::{aot_prof_on, prof_refusal, prof_run, tsc};
use super::{Core, Fault};
use crate::core::aot2::events::SPLIT;

impl Core {
    /// The fault an interpreter item of the last block raised, if any ([`Core::aot_try`] then
    /// returned true with the state of that step).
    pub fn aot_take_fault(&mut self) -> Option<Fault> {
        self.aot_hot.as_deref_mut().and_then(|h| h.fault.take())
    }

    /// Runs the enabled block starting at the pc when `limit` leaves room for all its steps and
    /// the guard holds; returns whether it ran (the pc is then the block's exit, or where an
    /// early bail-out left it). A fault of an interpreter item is left for [`Core::aot_take_fault`].
    ///
    /// The per-step cost is one compare of `pc` against the entry window (`aot_span`, 0 while
    /// disabled) and, inside it, one bitmap bit; everything else lives in [`Core::aot_enter`].
    #[inline(always)]
    pub fn aot_try(&mut self, limit: u64) -> bool {
        let o = self.pc.wrapping_sub(self.aot_lo);
        o < self.aot_span
            && self.aot_bits[(o >> 6) as usize] >> (o & 63) & 1 != 0
            && self.aot_enter(limit)
    }

    #[inline(never)]
    fn aot_enter(&mut self, limit: u64) -> bool {
        // the blocks do not charge the opt-in cycle costs (`cycle_costs.rs`): the interpreter does
        if self.cycle_costs {
            return false;
        }
        let Some(h) = self.aot_hot.as_deref() else {
            return false;
        };
        let Ok(i) = h.blocks.binary_search_by_key(&self.pc, |b| b.start) else {
            return false;
        };
        let b = h.blocks[i];
        if self.steps + u64::from(b.steps) > limit || !self.aot_ready(&b) {
            if aot_prof_on() {
                prof_refusal(self.aot_refusal_reason(&b, limit));
            }
            if let Some(h) = self.aot_hot.as_deref_mut() {
                h.per_block[i].misses += 1;
                h.total.misses += 1;
            }
            return false;
        }
        let s0 = self.steps;
        let t = aot_prof_on().then(tsc);
        let mut split = false;
        let res = match (b.run)(self) {
            Err(f) if f == SPLIT => {
                split = true;
                Ok(())
            }
            r => r,
        };
        if let Some(t) = t {
            prof_run(tsc() - t);
        }
        let done = self.steps - s0;
        let bailed = res.is_ok() && done < u64::from(b.steps);
        if let Some(h) = self.aot_hot.as_deref_mut() {
            for st in [&mut h.per_block[i], &mut h.total] {
                st.calls += 1;
                st.steps += done;
                st.native_steps += if bailed { 0 } else { u64::from(b.native) };
                st.bails += u64::from(bailed);
                st.splits += u64::from(split);
            }
            h.fault = res.err();
        }
        true
    }

    /// [`Core::run`] with the block hook: identical results, but an enabled block runs as one
    /// call whenever the pc reaches its start with room for all of its steps.
    pub fn run_aot(&mut self, max_steps: u64) -> Option<Fault> {
        // SHARC+ rules live in the interpreter only (docs/research/sharc-plus-census.md, ns4-nide)
        if self.sharc_plus || self.cycle_costs {
            return self.run(max_steps);
        }
        let limit = self.steps + max_steps;
        while self.steps < limit {
            if self.aot_try(limit) {
                if let Some(f) = self.aot_take_fault() {
                    return Some(f);
                }
                continue;
            }
            if let Err(f) = self.step() {
                return Some(f);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{nop_block, simd_core};

    #[test]
    fn a_sharc_plus_core_never_enters_a_block() {
        for (plus, calls) in [(false, 1), (true, 0)] {
            let mut a = simd_core();
            a.sharc_plus = plus;
            a.aot_install(vec![nop_block(a.pc, 2)]);
            assert_eq!(a.run_aot(2), None);
            assert_eq!(
                (a.steps, a.aot_hot_stats().calls),
                (2, calls),
                "plus = {plus}"
            );
        }
    }

    #[test]
    fn hook_enters_by_bitmap_counts_steps_and_matches_the_interpreter() {
        let mut a = simd_core();
        let mut b = simd_core();
        let blk = nop_block(a.pc, 2);
        a.aot_install(vec![blk, nop_block(a.pc + 100, 2)]);
        assert_eq!(a.aot_hot_ranges().len(), 2);
        assert_eq!(a.run_aot(2), None);
        assert_eq!(b.run(2), None);
        assert_eq!(a.state_mismatch(&b), None);
        let st = a.aot_hot_stats();
        assert_eq!((st.calls, st.steps, st.misses, st.bails), (1, 2, 0, 0));
        assert_eq!(a.aot_block_stats()[0].4.calls, 1);
        // a step limit shorter than the block is a miss and falls back to the interpreter
        let mut c = simd_core();
        c.aot_install(vec![nop_block(c.pc, 2)]);
        assert_eq!(c.run_aot(1), None);
        assert_eq!((c.aot_hot_stats().calls, c.aot_hot_stats().misses), (0, 1));
        c.disable_aot_hot();
        assert!(!c.aot_try(10) && c.aot_hot_ranges().is_empty());
    }
}
