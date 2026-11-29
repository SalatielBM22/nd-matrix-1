---
# ns4-nat1
title: 'SHARC uop engine Tier 2: inline native families (fixed ALU, moves, jumps)'
status: in-progress
type: task
priority: normal
created_at: 2026-11-28T12:00:00Z
updated_at: 2026-11-28T12:00:00Z
parent: ns4-lle1
---

## Context
PR #708 merged the two-tier uop engine (D260). Tier 2, `crates/nord-sharc/src/core/uop/native/` behind feature `uop-native`, was a skeleton: `enter` answered `Slow`, every emitter declined, no block carried a native entry. The ORG Core2 budget is 46.08 us per pass and the exact AOT v1 pass is about 161 us.

## Higher Goal
Run the 8 SHARC cores bit-exact in real time (`ns4-lle1`). Tier 2 must get to a pass that costs fewer host instructions than Tier 1 without giving up exactness: state at every exit equals `Core::step`.

## Acceptance Criteria
- [x] List which uop families are native today (none: skeleton) and which are after this change
- [x] Native blocks: call-threaded base (JIT module, exit protocol, deopt to the Tier 1 checked loop, install, `enter`) equal to the dispatch loop on every exit placement
- [x] Inline fixed ALU (18 opcodes, PEx and PEy, conditions), moves (immediate loads, index modifies, SRAM transfers of all address modes) and `NOP` plus plain conditional jumps, each with a fallback call of the Tier 1 handler when a guard fails
- [x] Differential tests native vs Tier 1 vs `Core::step` on random programs, at budget expiries, across interrupts and stop pcs, with one mutant per check proving it can fail (23 mutants)
- [x] Deterministic counters before and after (dispatch counts, host instructions) in the PR and `docs/specs/sharc-uop.md`
- [x] Default build (no `uop-native`) unchanged: no file outside `native/` changed
- [ ] CI green

## Out of Scope
Float inline family (`FAM_FLOAT`), block-local register promotion (`FAM_REGPROMO`), the translation worker (`native/service.rs`), the wiring of `Core::enable_uop` and `arm_for` (`drive/` and `runner/` belong to other sessions), measurements on the real ORG Core2 firmware image.

## Follow-ups (for the wiring package)
- [ ] Tombstone the native slot where a block is dropped (bean `ns4-hpcb`; `UopHot::drop_block`): `NativeTable::tombstone` has no caller, so slots are never reclaimed and after 4,096 translated blocks new blocks stay in Tier 1 (exact, a performance cliff).
- [ ] Call `uop_native_install` from `Core::enable_uop` and `arm_for`, and only from a non-real-time thread (it allocates and runs Cranelift).
- [ ] Float inline family, register promotion, translation worker.

## Summary of Changes
- `native/block.rs`, `jit.rs`, `enter.rs`, `install.rs`, `cache.rs`, `helpers.rs`, `ctx.rs`: one Cranelift function per block (the dispatch loop unrolled), exit protocol equal to `exec/dispatch.rs`, deopt to the Tier 1 checked loop when a handler lowers the room, install into the `NativeTable` with the identity of the block, `Core::enable_uop_native`, code memory freed with the module.
- `native/inline_fixed.rs`, `inline_move.rs`, `inline_flow.rs`, `cond.rs`: inline bodies behind guards that fall back to the Tier 1 handler of the same uop.
- Tests: `diff_exits`, `diff_fixed`, `diff_move`, `diff_flow`, `diff_events`, `diff_guards`, `diff_consts` (native vs Tier 1 vs `Core::step`, plus the engine counters and invalidation state), 23 mutants in `mutant.rs`; counters in `bench.rs`.
- Counters (callgrind, release, synthetic workloads): move heavy block 143.7 (Tier 1) and 122.0 (call-threaded) to 42.9 host instructions per step; short blocks 336.2 to 184.6. `docs/specs/sharc-uop.md` section 11.4.
- Not done: float family, register promotion, translation worker, the one-line wiring in `Core::enable_uop` and `arm_for` (other packages), ORG Core2 numbers (need the firmware image).
