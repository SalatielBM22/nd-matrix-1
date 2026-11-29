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
- [ ] probe the remaining stalls (block conflicts, external/IOP access, IDLE, cache) and the 21571 table
- [ ] cycle_measured.rs KNOWN list shrinks to empty or each remaining entry is explained

**Out of Scope**: peripheral timing (needs hardware).

**Summary of Changes**: (fill in on completion)
