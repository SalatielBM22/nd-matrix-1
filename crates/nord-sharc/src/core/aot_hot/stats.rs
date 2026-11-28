//! Counters of the enabled blocks: [`AotHotStats`], its difference, and the per-block and
//! summed readouts of an enabled core.
use super::Core;

/// Counters of the enabled blocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AotHotStats {
    /// Times a generated block ran (to the end or until it bailed out).
    pub calls: u64,
    /// Interpreter steps replaced by those calls (interpreter items included).
    pub steps: u64,
    /// Of `steps`, those run natively (a bailed-out call counts none).
    pub native_steps: u64,
    /// Times the pc was at a block start but the guard (or the step limit) refused.
    pub misses: u64,
    /// Calls that left a block early because an interpreter item changed guarded state.
    pub bails: u64,
    /// Steps run on the interpreter by the event paths of event-aware blocks (`aot2/events.rs`):
    /// a due event, and the whole batch an event falls into. These are inside `native_steps` (the
    /// block's static count), so `native_steps - ev_steps` is what really ran natively.
    pub ev_steps: u64,
    /// Calls of event-aware blocks that ended early through `SPLIT` (an interrupt was taken or the
    /// pc left the straight line at an event). Also counted in `bails`.
    pub splits: u64,
    /// Interrupts taken by the core (`irq.taken`, whole life of the core).
    pub taken: u64,
}

impl AotHotStats {
    /// The counts accumulated since `earlier` (a snapshot of the same counters).
    pub fn since(&self, earlier: &AotHotStats) -> AotHotStats {
        AotHotStats {
            calls: self.calls - earlier.calls,
            steps: self.steps - earlier.steps,
            native_steps: self.native_steps - earlier.native_steps,
            misses: self.misses - earlier.misses,
            bails: self.bails - earlier.bails,
            ev_steps: self.ev_steps - earlier.ev_steps,
            splits: self.splits - earlier.splits,
            taken: self.taken - earlier.taken,
        }
    }
}

impl Core {
    /// Counters summed over the enabled blocks.
    pub fn aot_hot_stats(&self) -> AotHotStats {
        self.aot_hot
            .as_deref()
            .map(|h| AotHotStats {
                ev_steps: self.aot_ev_steps,
                taken: self.irq.taken,
                ..h.total
            })
            .unwrap_or_default()
    }

    /// `(start, last, steps, native steps, counters)` of each enabled block.
    pub fn aot_block_stats(&self) -> Vec<(u32, u32, u32, u32, AotHotStats)> {
        self.aot_hot.as_deref().map_or_else(Vec::new, |h| {
            h.blocks
                .iter()
                .zip(&h.per_block)
                .map(|(b, s)| (b.start, b.last, b.steps, b.native, *s))
                .collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::{nop_block, simd_core};
    use super::*;

    #[test]
    fn stats_since_subtracts_a_snapshot() {
        let a = AotHotStats {
            calls: 5,
            steps: 50,
            native_steps: 40,
            misses: 3,
            bails: 1,
            ev_steps: 7,
            splits: 2,
            taken: 5,
        };
        let b = AotHotStats {
            calls: 2,
            steps: 20,
            native_steps: 10,
            misses: 1,
            bails: 0,
            ev_steps: 3,
            splits: 1,
            taken: 4,
        };
        let d = a.since(&b);
        assert_eq!(
            (d.calls, d.steps, d.native_steps, d.misses, d.bails),
            (3, 30, 30, 2, 1)
        );
        assert_eq!(
            (d.ev_steps, d.splits, d.taken),
            (4, 1, 1),
            "the three event counters subtract too"
        );
    }

    #[test]
    fn a_core_without_enabled_blocks_reports_empty_counters() {
        let mut c = simd_core();
        assert_eq!(c.aot_hot_stats(), AotHotStats::default());
        assert!(c.aot_block_stats().is_empty());
        let b = nop_block(c.pc, 2);
        c.aot_install(vec![b]);
        c.irq.taken = 3;
        c.aot_ev_steps = 5;
        let st = c.aot_hot_stats();
        assert_eq!((st.taken, st.ev_steps, st.calls), (3, 5, 0));
        assert_eq!(c.aot_block_stats().len(), 1);
    }
}
