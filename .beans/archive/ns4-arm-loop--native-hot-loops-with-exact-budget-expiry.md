---
# ns4-arm-loop
title: 'ARM0 hot loops: native laps with exact budget expiry, closed-form skip, stage-2 loop-watch (W3-LOOP)'
status: completed
type: task
priority: high
created_at: 2026-11-28T12:00:00Z
updated_at: 2026-12-22T19:06:37Z
parent: ns4-arm-sb
---

## Context
Work package W3-LOOP of `docs/specs/arm0-superblocks.md` (section 5, now 5.1). The T2 executor already runs a trace that loops to its head as native laps (`LOOP_BACK`, `Lap`), but every lap still dispatches every uop, the idle loop-watch of stage 2 was a skeleton (`loopwatch.rs` forwarded to stage 1), and no loop shape was recognised. Poll loops, counted delay loops and idle spin loops are what the firmware runs between timer ticks.

## Higher Goal
Every ARM tick under 1 ms, bit-exact against the interpreter (`ns4-lle1`, `ns4-arm-sb`): cheap hot loops without a second semantics.

## Acceptance Criteria
- [x] A trace that loops to its head runs native laps whose budget expires where the interpreter's does (tick budget, `until`/`stop_pc`, hooks, self-modifying code), checked at every budget of a sweep against the interpreter (`loopshape/diff.rs`).
- [x] Loop shapes recognised at trace assembly: counted `subs/bne` (and `sub/cmp/bne`, `add/cmp/bne`, `add/cmp/blo`) and `ldr/cmp/bne` polls (`loopshape.rs`).
- [x] A closed-form skip only for counted loops whose body writes nothing but the counter and the flags; polls and everything else keep iterating natively, polls are skipped only by the idle rule (stage-2 window in `loopwatch.rs`).
- [x] Differential tests: loop programs of every shape at every budget of a sweep, through the cacheless and the cached driver; whole ticks of the stage-2 tick against `Machine::run_tick_idle`.
- [x] Mutants `640..=649` registered additively in `sb/mutants.rs`, each killed by a named suite (`loopshape/kills.rs`, `loopwatch/tests.rs`).
- [x] Deterministic counters (uops dispatched per loop, before and after) recorded in `docs/specs/arm0-superblocks.md` section 5.1.
- [x] PR merged (not by this task).

## Out of Scope
- The native tier (`sb/native/*`, W3-NINT), `sb/stale*` and `sb/run/` internals, `sb/mutants.rs` beyond the additive registry entries.
- The seam (W4-SEAM): `Machine::run_tier`, `Machine::run_tick_idle` forwarding.
- Wall-clock claims (noisy host), G0 and G2 counters on the real firmware (no firmware here).
- Signed-exit counted loops, closed forms for loops with stores.

## Summary of Changes
- `sb/loopshape.rs` (new): `LoopShape` (`Counted`, `Poll`, `Other`), `classify`, `Counted::safe_laps`, `skip`, test-only dispatch and skip counters, mutants 640 to 646; `Sb::shape` is derived in `Sb::from_parts`; `exec_flow.rs` calls `skip` after each lap; `exec.rs` counts dispatches in test builds.
- `sb/loopwatch.rs`: stage 2 of idle v2. `run_tick_idle_v2` runs the tick through the trace driver when `cfg.enabled`, opens a window (`probing`, armed watch, `run_fast`, `same_state` at the watch pc), skips `k * L`, revalidates the traces after the tick's tail; mutants 647 to 649. `idle.rs`: `wake_at_end` and `progs` visible to the sibling.
- Tests: `loopshape/{diff,kills}.rs`, `loopwatch/tests.rs`; spec section 5.1 with the counter rows.

Reconciled 2026-12-22 against origin/main: Native hot laps, loop shapes and the closed-form skip are in crates/nord-arm/src/machine/sb/loopshape.rs and loopwatch.rs, with differential and mutant tests in loopshape/{diff,kills}.rs and loopwatch/tests.rs. Spec arm0-superblocks.md section 5.1 records the dispatch counters. Merged in PR #716.
