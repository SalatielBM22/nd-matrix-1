---
# ns4-jyvo
title: Probe SHARC+ MODE1/MODE2 write-readback and PCSTK flag bits on the 21571 simulator
status: todo
type: task
created_at: 2026-12-04T17:15:44Z
updated_at: 2026-12-04T17:15:44Z
parent: ns4-4f1r
---

**Context**: the CCES ArchDef (docs/research/cces-archdef-check.md) lists SHARC+ MODE1 without CSEL and with SELPE/SINEST/IPERREN/DPERREN/SPERREN (bits 31..27), MODE2 with SNEN (bit 0) and SLOWLOOP (bit 7) and no IRQ0E..IRQ2E, and PCSTK with ISCALL (bit 24) and ISINT (bit 25). The model stores every written MODE1/MODE2 bit and reads a plain PCSTK address (tagged ASSUMED in sysregs.rs).

**Higher Goal**: promote the last ASSUMED SHARC+ status-register facts to VERIFIED with ADI's own simulator before the trial ends.

**Acceptance Criteria**
- [ ] write-readback of MODE1, MODE2 with all-ones and single bits on the ADSP-21571 simulator (same method as docs/research/sharc-plus.md)
- [ ] PCSTK read after CALL and after an interrupt entry shows or hides ISCALL/ISINT
- [ ] model fixed with failing-first tests, or the facts tagged VERIFIED

**Out of Scope**: interrupt numbering (sharcplus-vectors), timing (cycle-costs).

**Summary of Changes**: (fill in on completion)
