---
# ns4-f8ya
title: Decide and model SHARC instruction cycle costs (branches, loops, PM reads)
status: todo
type: task
priority: high
created_at: 2026-11-29T06:03:52Z
updated_at: 2026-11-29T06:03:52Z
---

**Context**: docs/research/sharc-cycle-costs.md: the model counts 1 cycle per instruction; the CCES simulator counts 4 for a non-delayed branch, 2 for a delayed one, +1 for a flag read after COMP, +1 for a one-instruction loop, +1 for a PM data read, +2 for a dual DM+PM read. Pinned in core/cycle_measured.rs. Belongs under epic ns4-4f1r (PR #755) once merged.

**Higher Goal**: model timings (EMUCLK, TCOUNT, ISR spacing) that match the chip.

**Acceptance Criteria**
- [ ] decide whether the interpreter, JIT and AOT carry a per-instruction cost table (speed cost measured)
- [x] probe the remaining stalls (IOP access, L2, mode, DAG, flags, loops, PC stack) and the 21571 table (docs/research/sharc-stall-probes.md; block conflicts, IDLE and the instruction cache still open)
- [ ] cycle_measured.rs KNOWN_21489 / KNOWN_21571 lists shrink to empty or each remaining entry is explained

**Measured (PR research/stall-probes)**: SHARC+ costs are larger than the 21489's (jump 8 cold / 4 warm, call+return 22, IOP read 4, L2 read 10, MODE2 write 8, `RTI` 22); recommendation in docs/research/sharc-stall-probes.md (cold branch-class table first, then IOP/L2, MODE/FLAGS, DAG load).

**Out of Scope**: peripheral timing (needs hardware).

**Summary of Changes**: (fill in on completion)
