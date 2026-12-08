---
# ns4-n14d
title: 'SY frame words 2 to 5: find the consumer and route the layer pairs in the LLE bus'
status: todo
type: task
created_at: 2026-12-08T00:02:53Z
updated_at: 2026-12-08T00:02:53Z
---

**Context**
D301 / docs/research/sample-sy-slots.md: SAMPLE layers on B or C write SY frame words 2 and 4; SyNode (runner/audio_bus_sy.rs) taps layer A only, so 14 programs have no sample on A and 53 more lose their B/C samples in the LLE audio.

**Higher Goal**
LLE audio parity for SAMPLE programs.

**Acceptance Criteria**
- [ ] Identify what consumes the SY output frame (the DMA that sends it, the FX or mix input) and how words 2 to 5 reach the layer chains
- [ ] Opt-in route of the layer pairs in lle_system, test, no default change

**Out of Scope**
Default flips without the owner's OK.

**Summary of Changes**
Pending.
