---
# ns4-sbxp
title: 'ARM0 superblock executor: cut host work per guest instruction (profile first, bit-exact)'
status: completed
type: task
priority: high
created_at: 2026-11-28T17:30:00Z
updated_at: 2026-12-22T19:06:36Z
parent: ns4-lle1
---

## Context
PR 708 merged the ARM0 superblock tier. Its executor (`crates/nord-arm/src/machine/sb/exec*.rs`) dispatched family then kind, called the barrel shifter out of line and sent every long multiply, `ldm {.., pc}`, conditional `bl` and `clz` to the interpreter. On a real v1.68 boot slice it cost 90 host instructions per guest instruction run in a trace (callgrind `Ir`), more than the tier-1 predecode loop. The target of `ns4-lle1` is every 24 kHz ARM tick in under 1 ms of host time, so the executor's host work per guest instruction is the lever the executor owns.

## Higher Goal
Real-time bit-exact LLE of ARM0 (`ns4-lle1`): every 24 kHz tick (200,000 guest instructions at the assumed framing) simulated in under 1 ms. Feeds gate G2 of `ns4-arm-sb`.

## Acceptance Criteria
- [x] Deterministic profile of a real boot slice and of synthetic programs: dispatch counts by uop kind, adjacent pairs, trace-length histogram, exit mix, fused rate, `GENERIC*` classes run by the interpreter (`arm-sb-prof`, feature `sb-prof`; `arm-sb-prof - - -` needs no firmware)
- [x] Executor wins supported by the profile, bit-exact: flat `match u.kind` dispatch with the arms inline, `sub`/`add` flags without the 64-bit widening, fast arms for the long multiplies, `ldm {.., pc}`, `bl{cond}` and `clz`, slice-walking loop
- [x] Every change under the existing differential suites (L0/L1, `difftest`, fuzz); new arms have mutants `670..=684` (new block, additive), a differential suite, and a budget sweep at every instruction
- [x] Stop rule: rounds R3 (-2.6 %) and R4 (-4.6 %) are under 5 % in the executor counter; documented
- [x] Before/after counters recorded in `docs/specs/arm0-superblocks.md` section 13 (executor inclusive `Ir` 38.4 M to 21.8 M, window 101.9 M to 84.4 M, state digests equal to tier 1)
- [x] CI green on the PR (`cargo +1.100.0 fmt/clippy/test`, `check_tests.py`, `check_fw_derived.py`), all 11 checks on 0a7bebb

## Out of Scope
- `sb/run/*`, `sb/stale*`, `sb/native/*`, `sb/loopwatch.rs` (other sessions). The measured remainder outside the executor (SipHash in `run_hook` 14 %, plain steps on hooked pages 12 %, driver 8 %, `Dynamic` exits at function returns) is listed as follow-ups in the spec.
- New kind ids: none was needed (the profile showed no adjacent pair above 2.8 % of dispatches).
- Wiring `Machine::run_tier` (W4-SEAM).

## Summary of Changes
- `exec/flat.rs` (new): the flat dispatch loop; `exec_alu/table.rs` and `exec_alu/special.rs` (new): the literal id table and one inline function per specialised id; `exec_flow/fast.rs` (new): direct arms for four `GENERIC*` classes with mutants 670..=684; `exec/prof.rs` (new): `sb-prof` counters.
- `crates/nord-tools/src/bin/arm_sb_prof*` (new): profile and callgrind window driver, `--check` runs tier 1 and tier 2 from one boot.
- Spec section 13 with the method, the tables and the follow-ups.

Reconciled 2026-12-22 against origin/main: The profiler (crates/nord-tools/src/bin/arm_sb_prof, feature sb-prof) and the executor changes (crates/nord-arm/src/machine/sb/exec/flat.rs, exec_alu/table.rs, exec_alu/special.rs, exec_flow/fast.rs with mutants 670 to 684) are on main. Counters and the stop rule are recorded in docs/specs/arm0-superblocks.md section 13. PR #718 merged with green check runs.
