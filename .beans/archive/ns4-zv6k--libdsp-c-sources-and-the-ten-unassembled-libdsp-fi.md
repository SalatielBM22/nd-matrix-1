---
# ns4-zv6k
title: libdsp C sources and the ten unassembled libdsp files against the firmware
status: completed
type: task
priority: low
created_at: 2026-11-29T05:42:54Z
updated_at: 2026-11-29T05:42:54Z
parent: ns4-4f1r
---

**Context**: docs/research/adi-lib-vs-firmware.md found no ADI library assembly in the DSP images. Not excluded: C routines compiled with cc21k -O, other options, and ten libdsp files that did not assemble standalone (CFFT-style macros).

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [x] build the C sources and the ten files with their macros, repeat the window search (vendor Makefiles via `tools/check_cces_libdsp.py build`; the first search used the wrong byte order)
- [x] adi-lib-vs-firmware.md updated with the result

**Out of Scope**: any routine the firmware does not call

**Summary of Changes**
- `tools/check_cces_libdsp.py` (+ tests): `build` runs the vendor Makefile of libdsp, libc or libcc from a temporary copy (all macros and char-size flavours, 0 build errors; the ten files build); `search` converts the object byte order to the flat-image order and counts 8-byte window hits with two controls.
- `docs/research/adi-lib-vs-firmware.md`: the first search compared the wrong byte order (void); repeated for 5 library builds: 26 to 396 hits, longest run 4 windows, no routine; conclusion unchanged. Also checked: the `489_spi` kernel as a positive control (232 of 555 windows).
- No firmware bytes committed; `check_fw_derived.py` unchanged.
