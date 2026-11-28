//! The native code table: fixed-capacity slots holding block entry addresses.
//!
//! OWNER: W4-NCORE. Installation happens into a pre-sized table; a full table refuses the install
//! and the block runs in Tier 1; a dropped block's slot becomes a tombstone that routes to Tier 1.
//! The table owns the code memory (`NativeModule`), so the code lives exactly as long as the
//! engine: it is freed when the engine is disabled or re-armed (a dropped block's code stays
//! allocated until then, a bounded leak: one function per translated block, and a re-translated
//! block gets a new slot only at the next `uop_native_install`). Each slot also keeps the
//! identity of the block it was emitted for (`BlockInfo`) and the static per-uop tables the
//! counters use; `enter` refuses a block whose identity no longer matches.
use super::jit::NativeModule;
use crate::core::uop::types::NONE;
use std::cell::Cell;

/// The counters as separate cells: the entry path adds a handful of numbers to them, each one a
/// load, an add and a store (a `Cell<NativeStats>` copy costs several times that). `inline_gross`
/// counts inline-capable uops attempted, including those whose guard failed; [`NativeTable::stats`]
/// turns it into the net figures.
#[derive(Default)]
pub(super) struct Counters {
    pub entries: Cell<u64>,
    pub declined: Cell<u64>,
    pub attempted: Cell<u64>,
    pub inline_gross: Cell<u64>,
    pub fallbacks: Cell<u64>,
    pub helper_calls: Cell<u64>,
    pub deopts: Cell<u64>,
}

impl Counters {
    /// Adds `n` to `c`.
    #[inline(always)]
    pub fn add(c: &Cell<u64>, n: u64) {
        c.set(c.get() + n);
    }

    fn reset(&self) {
        for c in [
            &self.entries,
            &self.declined,
            &self.attempted,
            &self.inline_gross,
            &self.fallbacks,
            &self.helper_calls,
            &self.deopts,
        ] {
            c.set(0);
        }
    }
}

/// How a uop of a native block runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UopMode {
    /// A call of the Tier 1 handler (no emitter took it, or it is not an inline kind).
    Call,
    /// Inline, no guard: runs in the generated code and never calls.
    Inline,
    /// Inline behind guards: calls the handler when a guard fails.
    InlineGuarded,
}

/// What a slot remembers about its block.
#[derive(Clone, Debug)]
pub struct BlockInfo {
    pub pc: u32,
    pub len: u32,
    pub code_hash: u64,
    /// `uops[k]` inline or guarded-inline uops among the first `k` uops (`len + 1` entries).
    pub inline_prefix: Box<[u32]>,
    /// Calls of `native_after` / `native_quiet` among the first `k` uops (`len + 1` entries).
    pub helper_prefix: Box<[u32]>,
}

/// Counters of the native tier. Deterministic: counts, never times. Updated by `enter` after
/// each native run from the exit (uops attempted) and the one dynamic counter of the generated
/// code (guards that failed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NativeStats {
    /// Native entries (blocks started in generated code).
    pub entries: u64,
    /// Entries that ran Tier 1 because the room did not cover the block or the slot's identity
    /// no longer matched the block.
    pub declined: u64,
    /// Uops attempted by generated code (a uop that exits `Slow` or `Fault` counts: it was
    /// reached).
    pub attempted: u64,
    /// Of those, run inline (no handler call).
    pub inline_uops: u64,
    /// Calls of a Tier 1 handler from generated code: call-threaded uops plus failed guards.
    pub handler_calls: u64,
    /// Failed guards of inline uops (included in `handler_calls`).
    pub fallbacks: u64,
    /// Calls of `native_after` and `native_quiet`, by static count over the attempted uops.
    pub helper_calls: u64,
    /// Entries that handed the rest of the block to the Tier 1 checked loop (room lowered).
    pub deopts: u64,
}

/// Slots in the table. ASSUMED: ORG Core2 has about 1,000 blocks (design section 5); 4,096 leaves
/// room for the other cores' programs and overlays.
pub const SLOTS: usize = 4096;

/// Entry address per slot; 0 marks a free or tombstoned slot.
pub struct NativeTable {
    entries: Box<[usize]>,
    infos: Vec<Option<BlockInfo>>,
    used: usize,
    pub(super) module: Option<NativeModule>,
    counters: Counters,
}

impl Default for NativeTable {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeTable {
    /// An empty table of [`SLOTS`] slots.
    pub fn new() -> Self {
        NativeTable {
            entries: vec![0; SLOTS].into_boxed_slice(),
            infos: vec![None; SLOTS],
            used: 0,
            module: None,
            counters: Counters::default(),
        }
    }

    /// Slots in the table.
    pub fn capacity(&self) -> usize {
        self.entries.len()
    }

    /// Slots holding an entry.
    pub fn len(&self) -> usize {
        self.used
    }

    /// Whether no slot holds an entry.
    pub fn is_empty(&self) -> bool {
        self.used == 0
    }

    /// Stores `entry` (non-zero) in the first free slot and returns its index, or `None` when the
    /// table is full. Never allocates.
    pub fn install(&mut self, entry: usize) -> Option<u32> {
        debug_assert!(entry != 0, "0 marks a free slot");
        let slot = self.entries.iter().position(|e| *e == 0)?;
        self.entries[slot] = entry;
        self.used += 1;
        u32::try_from(slot).ok().filter(|s| *s != NONE)
    }

    /// [`NativeTable::install`] with the identity of the block the code was emitted for.
    pub fn install_block(&mut self, entry: usize, info: BlockInfo) -> Option<u32> {
        let slot = self.install(entry)?;
        self.infos[slot as usize] = Some(info);
        Some(slot)
    }

    /// The identity of the block in `slot`.
    pub fn info(&self, slot: u32) -> Option<&BlockInfo> {
        self.infos.get(slot as usize)?.as_ref()
    }

    /// The counters.
    pub fn stats(&self) -> NativeStats {
        let c = &self.counters;
        let (attempted, gross, fallbacks) =
            (c.attempted.get(), c.inline_gross.get(), c.fallbacks.get());
        NativeStats {
            entries: c.entries.get(),
            declined: c.declined.get(),
            attempted,
            inline_uops: gross - fallbacks,
            handler_calls: attempted - gross + fallbacks,
            fallbacks,
            helper_calls: c.helper_calls.get(),
            deopts: c.deopts.get(),
        }
    }

    /// The counters of the table, for the entry path (`enter`), which adds to them one by one.
    pub(super) fn counters(&self) -> &Counters {
        &self.counters
    }

    /// Zeroes the counters.
    pub fn reset_stats(&self) {
        self.counters.reset();
    }

    /// The entry of `slot`, or `None` when it is free, tombstoned or out of range.
    pub fn get(&self, slot: u32) -> Option<usize> {
        self.entries.get(slot as usize).copied().filter(|e| *e != 0)
    }

    /// Frees `slot`; its block runs in Tier 1 from now on.
    pub fn tombstone(&mut self, slot: u32) {
        if let Some(e) = self.entries.get_mut(slot as usize) {
            self.used -= usize::from(*e != 0);
            *e = 0;
            self.infos[slot as usize] = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_get_and_tombstone_reuse_slots_without_growing() {
        let mut t = NativeTable::new();
        assert_eq!((t.capacity(), t.is_empty()), (SLOTS, true));
        assert_eq!((t.install(0x1000), t.install(0x2000)), (Some(0), Some(1)));
        assert_eq!((t.get(1), t.get(2), t.len()), (Some(0x2000), None, 2));
        t.tombstone(0);
        t.tombstone(0);
        assert_eq!((t.get(0), t.len()), (None, 1));
        assert_eq!(t.install(0x3000), Some(0), "the freed slot is reused first");
        assert_eq!(t.capacity(), SLOTS);
    }

    #[test]
    fn a_full_table_refuses_the_install() {
        let mut t = NativeTable::new();
        for k in 0..SLOTS {
            assert!(t.install(k + 1).is_some());
        }
        assert_eq!(t.install(0xFFFF), None);
        assert_eq!(t.get(SLOTS as u32), None);
    }
}
