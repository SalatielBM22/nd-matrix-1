---
# ns4-lle9
title: 'lle-gates: reproducible wall-clock gate measurement for the LLE engines'
status: in-progress
type: task
priority: normal
created_at: 2026-11-28T15:00:00Z
updated_at: 2026-11-28T19:30:00Z
parent: ns4-lle1
---

## Context
The Phase 8 gates that need a clock (SHARC G3, G3-RT; ARM G2 and the heavy tick) came from several benches with different load handling, no exactness check before a number, and no shared protocol. `docs/research/lle-gates-howto.md` has the protocol; the tool is `crates/nord-tools/src/bin/lle_gates.rs` (`cargo run --release -p nord-tools --bin lle-gates`), PR #706.

## Higher Goal
Decide with numbers taken the same way every time whether the exact SHARC uop engine and the ARM0 superblock tier reach real time, and never print a PASS for an engine that is not exact or a host that was busy.

## Acceptance Criteria
- [x] SHARC ORG and PNO Core2 passes per engine (interp, aot, uop, uop-checked, uop-native) with message scripts, steps per pass for every engine; PNO Core2 on preset `org`
- [x] ARM0 tick loop per tier and per budget (200000, 300000, 456000), `noskip` vs `sb` like for like, build-free ticks reported apart
- [x] Exactness before timing (steps and end state, ARM state hash and message digest); `EXACTNESS FAILED` gives no verdict and exit 3
- [x] Host load observed before, between, during and after runs; 10 % limit; timings refused or withheld
- [x] Exit codes: 1 gate FAIL (or `--strict`), 3 failure or inexact, 4 refused; no panics lose the report
- [x] Gates use min..max disjointness; counts evaluated by `tools/uop_gates.py` with its status kept
- [ ] Real numbers taken on the owner's machine (not in the cloud) and recorded in the design notes
- [ ] Seam landed: `sb` with idle skipping, `noskip` retired; `arm_sb_ab.rs` retired

## Out of Scope
G1 (exactness suites), K0 and the ARM G0 counters (`arm-sb-bench`), K4, native ARM tier, per-CPU load, CPU pinning from inside the tool.

## Summary of Changes
Tool and how-to added in PR #706; see the how-to for the protocol and the exit codes.

- 2026-12-20 real-firmware run (`docs/research/lle-realtime-gates.md`, commit `4366ff9f`): ran `lle_gates` (note: binary target is `lle_gates`, underscore, not `lle-gates`) on `AMD Ryzen 9 5900XT` (16c/32t) with 3 measured rounds per engine/tier. Host was 48–100% loaded, so wall-clock verdicts are INDICATIVE only (quiet-host run still open). Exactness-first check verified: caught ORG Core2 `org-system-load-core2.script` leaving steady state within 16 warm-up passes (`EXACTNESS FAILED`, exit 3, timings withheld). Structural G2/K3 gates ran via `tools/uop_gates.py`. Found two tool defects: bin name mismatch (`lle_gates` vs `lle-gates`) and empty `steady_us` reporting `xinf` on cold `--phase-scale 10` ARM0 runs.
