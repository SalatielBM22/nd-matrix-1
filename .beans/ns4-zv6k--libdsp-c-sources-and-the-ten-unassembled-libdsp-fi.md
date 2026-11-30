---
# ns4-zv6k
title: libdsp C sources and the ten unassembled libdsp files against the firmware
status: todo
type: task
priority: low
created_at: 2026-11-29T05:42:54Z
updated_at: 2026-11-29T05:42:54Z
parent: ns4-4f1r
---

**Context**: docs/research/adi-lib-vs-firmware.md found no ADI library assembly in the DSP images. Not excluded: C routines compiled with cc21k -O, other options, and ten libdsp files that did not assemble standalone (CFFT-style macros).

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [ ] build the C sources and the ten files with their macros, repeat the window search
- [ ] adi-lib-vs-firmware.md updated with the result

**Out of Scope**: any routine the firmware does not call

**Summary of Changes**: (fill in on completion)
