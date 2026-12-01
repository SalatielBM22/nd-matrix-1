# SHARC interrupt vectors checked against the CCES sources

Checked: 2026-11-29.
Sources: CCES 2.12.1 `SHARC/lib/src/crt_src/int_vector_code_214xx.asm` (ADI's ADSP-214xx vector table), `SHARC/include/def21489.h` (IRPTL and LIRPTL bit defines); model `crates/nord-sharc/src/core/{vectors,interrupts}.rs`.
Question: do the vector numbering, the hardware status-stack pushes and the IRPTL/LIRPTL latch bits of the model agree with ADI's own sources?

## Method

`python tools/check_cces_vectors.py` reads both vendor files from the local CCES install (never copied into the repository, D20) and compares them with `NAMES`, `PUSHES_STATUS` and `slot()` of the model. `tools/tests/test_check_cces_vectors.py` pins the parsers with synthetic text (and runs the real check when CCES is installed).

## Findings

| Check | Result |
|---|---|
| 42 vectors, order and names | identical to the table (entry `n` at `4 * n`, four instructions each, so 12 short words: matches `VECTOR_PARCELS`) |
| Vector 7 | reserved (`RTI` x4), as `RSV7` |
| Hardware STS push | `INT_IRQ` entries only: vectors 4, 8, 9, 10, 32 = `PUSHES_STATUS`; every other vector executes `PUSH STS` itself |
| IRPTL/LIRPTL bit of each of 41 named vectors | equals `slot()` (for example `SFT0I` = IRPTL 28, `P17I` = LIRPTL 8) |

No difference found; the tags in `vectors.rs` and `interrupts.rs` are now VERIFIED against ADI sources instead of the PRM tables alone.

## Implications

* The firmware images' vector table (32 vectors of 12 parcels up to `0x12017F`) has the layout of ADI's `int_vector_code_214xx.asm`, which is where the ADI-style `JUMP dispatcher (DB); PUSH STS; ASTAT = id` sequences come from.

## Follow-ups

* `ENTRY_STALL = 4` (cycles from recognising an interrupt to the first vector instruction) stays ASSUMED. The CCES C runtime installs these vectors, so a simulator probe would run ADI's dispatcher too; the fixture would then have to include that library code. Not built.
* `SHARC/lib/src/crt_src/214xx_hdr.asm` (start-up) was compared with the firmware: no window of it occurs in the five images, see [cces-startup-boot-check](cces-startup-boot-check.md) (`libcc_src` run-time files were checked in [adi-lib-vs-firmware](adi-lib-vs-firmware.md)).
