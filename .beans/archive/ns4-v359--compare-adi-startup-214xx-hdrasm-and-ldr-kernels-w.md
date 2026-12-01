---
# ns4-v359
title: Compare ADI startup (214xx_hdr.asm) and ldr kernels with the boot assumptions
status: completed
type: task
priority: low
created_at: 2026-11-29T05:42:53Z
updated_at: 2026-11-29T05:42:53Z
parent: ns4-4f1r
---

**Context**: SHARC/lib/src/crt_src/214xx_hdr.asm (start-up) and the SHARC/ldr kernels other than 489_spi are readable in the CCES install; only the 489_spi kernel and the vector table were compared so far (docs/research/audio-clock.md, sharc-interrupt-vectors.md).

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [x] differences with the model's boot/start-up assumptions listed in a research note (counts and indexes only, no vendor text, D20): `docs/research/cces-startup-boot-check.md`
- [x] any ASSUMED tag it settles is updated (none settled; the "489_spi" provenance is refined to the 469/479/489 tie in `audio-clock.md`)

**Out of Scope**: copying vendor source into the repository

**Summary of Changes**
- `tools/check_cces_boot.py` (+ tests): `kernels` compares the firmware boot kernel with the 32 CCES loader kernels (469/479/489_spi tie at 153 of 204 words; 479 and 489 share 201 words), `vectors` compares the 2157x vector table with ADI's `int_vector_code_SC5XX` (128 slots, reset slot 5 in both), `windows` searches the assembled start-up and vector files in the five images (0 hits, control 0).
- `docs/research/cces-startup-boot-check.md`; `audio-clock.md` and `sharc-interrupt-vectors.md` updated. No model change.
