---
# ns4-v359
title: Compare ADI startup (214xx_hdr.asm) and ldr kernels with the boot assumptions
status: todo
type: task
priority: low
created_at: 2026-11-29T05:42:53Z
updated_at: 2026-11-29T05:42:53Z
parent: ns4-4f1r
---

**Context**: SHARC/lib/src/crt_src/214xx_hdr.asm (start-up) and the SHARC/ldr kernels other than 489_spi are readable in the CCES install; only the 489_spi kernel and the vector table were compared so far (docs/research/audio-clock.md, sharc-interrupt-vectors.md).

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [ ] differences with the model's boot/start-up assumptions listed in a research note (counts and indexes only, no vendor text, D20)
- [ ] any ASSUMED tag it settles is updated

**Out of Scope**: copying vendor source into the repository

**Summary of Changes**: (fill in on completion)
