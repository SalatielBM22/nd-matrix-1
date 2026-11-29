---
# ns4-nint
title: 'ARM0 native tier integration: backend, access-log differential, seeded sweep (W3-NINT)'
status: completed
type: task
priority: normal
created_at: 2026-11-28T09:00:00Z
updated_at: 2026-11-28T12:00:00Z
parent: ns4-arm-sb
---

## Context
`NativeBackend` was a skeleton (`compile` returned `None`), so `SbConfig::native` never ran native code, and the native memory suites compared final state only: the access log and the order of stores were never compared against the interpreter.

## Higher Goal
ns4-lle1 / ns4-arm-sb: a bit-exact native tier that the driver reaches through the existing config flag and that falls back to tier 2 on anything it does not lower.

## Acceptance Criteria
- [x] The native memory differential runs against the testkit `LogBus` and compares the ordered access log `(kind, address, value, pc)`; a wrong store order (mutants 894, 895) is caught.
- [x] The native backend is wired for the driver: `native::backend::attach` installs it behind `SbConfig::native` (the product call site belongs to the seam work package; no product code calls it yet), `run_sb_full` / `run_fast` reach it, traces fall back to the tier 2 executor when a trace is not compiled, leave for the interpreter at an `Unsupported` uop, and stay bit-exact.
- [x] The differential covers the fused kinds and the multiply kinds 108..111.
- [x] A seeded, deterministic native-vs-tier-2-vs-interpreter sweep exists and its result is in `docs/specs/arm0-superblocks.md` (native rows).
- [x] Native mutants 894..899 are registered additively in `sb/mutants.rs` and killed.

## Out of Scope
Native lowering of the multiplies, chaining v2 (`link.rs`), rebuilding a full module at a pass boundary, adding a target to `NATIVE_TARGET_PROVEN`, `sb/run/` and `sb/stale*` and `sb/fuse/*`.

## Summary of Changes
- `native/backend.rs`: the real `NativeBackend` (`compile`, `run`, `release`, `attach`), `for_evidence()` for hosts that are not yet a proven target; mutants 896..899.
- `native/codegen.rs`: `build_function_report` / `Lowered` so a trace that would only leave at once is left on tier 2.
- `native/accesslog.rs`, `lower_mem/access.rs::record`, `abi.rs::CTL_PAD`: a test-only recorder of native accesses; mutants 894, 895.
- `native/difftest.rs`, `difftest_log.rs`, `difftest_kinds.rs`, `backend_tests.rs`: the end-to-end, LogBus and fused/multiply differentials.
- `docs/specs/arm0-superblocks.md`: native rows.
