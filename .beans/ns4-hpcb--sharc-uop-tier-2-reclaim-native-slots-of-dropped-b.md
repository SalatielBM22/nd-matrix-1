---
# ns4-hpcb
title: 'SHARC uop Tier 2: reclaim native slots of dropped blocks'
status: todo
type: task
created_at: 2026-11-28T23:24:55Z
updated_at: 2026-11-28T23:24:55Z
parent: ns4-lle1
---

## Context
PR 723 (`ns4-nat1`) added the `NativeTable` (4,096 slots, `native/cache.rs`) and native install. Two slot leaks remain, found in review:

- `NativeTable::tombstone` (`cache.rs`) has no caller, and `UopHot::drop_block` leaves `Block::native` set. A dropped or retranslated block therefore keeps its slot and its code. After 4,096 translated blocks over the life of an engine, new blocks get no slot (`NativeReport::table_full`) and silently stay in Tier 1. That is exact, but a performance cliff, and nothing reports it after install.
- Spec `docs/specs/sharc-uop.md` 11.5 mentions only the code-memory leak (a dropped block's function stays allocated until the engine is disabled or re-armed).

Install (`install_into`) allocates and runs Cranelift. The wiring must never call it from a real-time pass thread.

## Higher Goal
Run the 8 SHARC cores bit-exact in real time (`ns4-lle1`): a long-running engine (retranslation by `uop_maintain`, overlays) must keep native entries for its live blocks.

## Acceptance Criteria
- [ ] `drop_block` (and every retranslation that replaces a block) tombstones its slot and clears `Block::native`; a test fills the table, drops blocks and installs new ones into the freed slots
- [ ] A slot that is reused never runs the old block's code (the entry check on `pc`, `len`, `code_hash` still sends a stale slot to Tier 1; add a test for a reused slot)
- [ ] Code memory of a tombstoned block is reclaimed, or the leak is bounded and documented with its limit in spec 11.5
- [ ] `table_full` after install is visible to the caller of the wiring (counter or log), not only in `NativeReport`
- [ ] The wiring of `Core::uop_native_install` (`runner/uop_pass/engines.rs::arm_for`) calls it only from the arming thread, never from the pass thread; a test or a doc comment on the call says so
- [ ] Spec 11.5 states the slot and code lifetime

## Out of Scope
The wiring itself (`runner/`, `drive/`), the translation worker (`native/service.rs`), register promotion, the float family.

## Summary of Changes
(open)
