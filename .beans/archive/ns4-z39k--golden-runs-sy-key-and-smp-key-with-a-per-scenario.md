---
# ns4-z39k
title: Golden runs sy-key and smp-key with a per-scenario EEPROM
status: completed
type: task
created_at: 2026-12-01T00:17:11Z
updated_at: 2026-12-23T00:00:00Z
blocked_by:
    - ns4-hx3v
---

**Context**: with the boot stream (ns4-hx3v) SY and SMP get their messages in the golden world, but sy-key and smp-key were still PENDING, took the directory's default program, and their uop matrix rows failed as vacuous.

**Higher Goal**: a golden that can disagree about SY and SMP before the SY FIFO bias default flips (D274, PR 775).

**Acceptance Criteria**
- [x] Scenario.eeprom names a file under DIR/arm; the fingerprint carries its name and bytes
- [x] tools/make_program_eeprom.py writes that file from a .ns4p
- [x] sy-key and smp-key run; PENDING path kept and unit-tested
- [x] sharc=uop rows are SKIPPED when every loaded chip is SY or SMP
- [x] real images: matrix, --write and --check pass
- [x] CI green, owner review (PR #784 merged to `main` 2026-12-01 by `ymatrix1` with `CI result: success`)

**Out of Scope**: making SY audible (needs fifo-pace), ORG and FX images, D274.

## Summary of Changes
2026-12-23: closed on evidence. `Scenario.eeprom`, `tools/make_program_eeprom.py` and the `sy-key` / `smp-key` runs landed in PR #784.
