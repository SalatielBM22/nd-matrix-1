---
# ns4-nxg1
title: 'SHARC native tier: test the exit-index guard, one-strike poison, wiring gate'
status: completed
type: task
created_at: 2026-11-30T18:30:00Z
updated_at: 2026-11-30T18:30:00Z
parent: ns4-lle1
---

## Context
PR #723 (`ns4-nat1`) merged the native tier. Its review found that the guard in `native/enter.rs` (`if (idx as usize) > n`, a run that left no valid exit index) had no test: replacing it with `if false && ...` still passed all native tests. Spec 12.7 called the panic "fail-closed", but a panic is fail-loud. OQ53 (two macOS arm64 failures, cause unproven) had no stated condition for wiring `enter` into the drive loop.

## Higher Goal
Run the SHARC cores bit-exact in real time (`ns4-lle1`): the native tier may enter the drive loop only after its one open failure mode is understood or the evidence bar in OQ53 is met.

## Acceptance Criteria
- [x] A test runs `enter` on a block whose function leaves the exit index unset and asserts the panic message; a second one for an index past the block; both fail with the guard disabled
- [x] One strike: the first bad exit poisons the table, every later entry of that engine runs Tier 1 and equals `exec::run_block`; the flag survives `reset_stats` and `tombstone`
- [x] Spec 12.7 says fail-loud, documents the one-strike rule and states the gate for enabling the feature and the tier (the feature is wired behind `uop-native`; install is not called yet), with the four cause candidates
- [x] OQ53 states the gate: N consecutive green macOS runs (N at least 10) AND an arm64 loop of 30 or more passes, and the cause candidates
- [x] CI green on the PR head (`17370bda`: Rust 1.100.0 on macOS, Windows and Ubuntu, cargo-about, copyleft, DCO, CodeQL)

## Out of Scope
Finding the root cause of the macOS failures (needs an arm64 host: icache invalidation after writing code, W^X toggling, slot reuse after `drop_block`, an arm64 lowering fault), the wiring itself (`drive/`, `runner/`), slot reclaim (`ns4-hpcb`).

## Summary of Changes
- `native/enter.rs`: `enter` checks `NativeTable::is_poisoned` first (Tier 1, counted as declined), poisons the table before `bad_exit` panics; three tests with stub block functions (`leaves_the_index_unset`, `stores_an_index_past_the_block`).
- `native/cache.rs`: `NativeTable::poison` / `is_poisoned` (a `Cell<bool>`), one test.
- `docs/specs/sharc-uop.md` 12.7, `docs/OPEN-QUESTIONS.md` OQ53.
- Review round: gate restated against what is wired (the tier is opt-in behind `uop-native`; nothing outside `native/` calls `uop_native_install` yet), cause candidates added to OQ53 and 12.7, test imports grouped.
- Mutation check: with the guard replaced by `if false && ...`, the three new tests fail; restored, all pass.
