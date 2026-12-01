---
# ns4-1m9v
title: 'Core probe: MODE1.SRCU swap, PC-stack overflow, FADDR/DADDR, SIMD STKY pairing'
status: completed
type: task
priority: normal
created_at: 2026-11-29T05:42:52Z
updated_at: 2026-12-01T13:02:22Z
parent: ns4-4f1r
---


**Context**: Model assumptions still ASSUMED in code: the multiplier ignores the MODE1.SRCU result-register swap (multiplier.rs), an overflowing PC-stack push is lost and PCSTKP reads 31 (stacks.rs), FADDR/DADDR read equal to the pc (sysregs.rs), STKYy pairs with STKYx in SIMD moves (moves.rs, reg_moves.rs). All are core-only and measurable on the 21489 simulator (see core_measured.rs and gen_core_probe.py for the pattern).

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [x] one probe per fact, measured dump and test
- [x] each ASSUMED tag either VERIFIED or corrected with a unit test (SRCU swap and STKY pairing VERIFIED; PC stack overflow corrected on SHARC+; FADDR/DADDR and the SRCU one-instruction latency measured, model not changed: pipeline function not modelled, follow-up in OQ37)

**Out of Scope**: peripherals (not modelled by the simulator)

**Summary of Changes**
- `gen_corefacts_probe.py` (modes `facts`, `ovf`, `ovf2`), fixture, measured dumps (21489 and 21571), `corefacts_measured.rs` (5 tests), results in `docs/research/sharc-core-facts-probes.md`.
- SRCU: the swap is modelled and VERIFIED; the simulators apply it one instruction after the toggle (same on both), the model at once (open, OQ37).
- PC stack overflow: SHARC+ keeps 30 entries, `PCSTKP` 30, empty `PCSTK` `0x7FFFFFFF` (fixed, gated on `sharc_plus`, tests in `stacks.rs`); the 21489 simulator halts, so its `PCSTKP` 31 stays ASSUMED.
- FADDR/DADDR: both simulators read a fetch-pipeline distance ahead of the pc; model unchanged, comment updated.
- SIMD STKYy pairing: VERIFIED on both simulators; ASSUMED tags in `reg_moves.rs` and `moves.rs` upgraded.
