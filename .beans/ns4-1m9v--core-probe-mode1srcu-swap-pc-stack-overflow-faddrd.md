---
# ns4-1m9v
title: 'Core probe: MODE1.SRCU swap, PC-stack overflow, FADDR/DADDR, SIMD STKY pairing'
status: todo
type: task
priority: normal
created_at: 2026-11-29T05:42:52Z
updated_at: 2026-11-29T05:42:52Z
parent: ns4-4f1r
---

**Context**: Model assumptions still ASSUMED in code: the multiplier ignores the MODE1.SRCU result-register swap (multiplier.rs), an overflowing PC-stack push is lost and PCSTKP reads 31 (stacks.rs), FADDR/DADDR read equal to the pc (sysregs.rs), STKYy pairs with STKYx in SIMD moves (moves.rs, reg_moves.rs). All are core-only and measurable on the 21489 simulator (see core_measured.rs and gen_core_probe.py for the pattern).

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [ ] one probe per fact, measured dump and test
- [ ] each ASSUMED tag either VERIFIED or corrected with a unit test

**Out of Scope**: peripherals (not modelled by the simulator)

**Summary of Changes**: (fill in on completion)
