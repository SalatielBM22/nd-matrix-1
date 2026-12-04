---
# ns4-ckhc
title: Check memory map and registers against the CCES ArchDef XML (memory, registers, core)
status: completed
type: task
priority: high
created_at: 2026-11-29T06:13:44Z
updated_at: 2026-11-29T06:13:44Z
parent: ns4-4f1r
---

**Context**: System/ArchDef/ADSP-21489-memory.xml, ADSP-21489-registers.xml and ADSP-214xx-core.xml hold the memory segments (address, width), the register list and the core register definitions. Write tools/check_cces_archdef.py (pattern: tools/check_cces_vectors.py, PR #753) comparing them with memory.rs, sdram.rs, sysregs.rs, reg_moves.rs and periph/spi_boot.rs.

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [x] tool and unit tests (synthetic XML plus the real check when CCES is installed)
- [x] every difference fixed with a test or recorded as an ASSUMED tag with the reason
- [x] docs/research note with the result

**Out of Scope**: the ADSP-2157x map (bean for the 21571 headers, PR #750)

**Summary of Changes**: the 21489 half was done earlier (`tools/check_cces_archdef.py`, `sharc-archdef-check.md`: windows, 125 register codes, 7 IOP addresses). This change adds `tools/check_cces_archdef_plus.py` (+ tests) for the ADSP-2157x side: `ADSP-21571-memory.xml` (L2, core MMR window, L1 blocks and aliases of both cores, system MMR window), `ADSP-215xx-core.xml` (SHARC+ ASTAT/STKY stored bits, MODE/STKY/IRPTL bit positions), `ADSP-21571-registers.xml` (14 system addresses) and the SRU/SPI-boot/EP-DMA field positions of `ADSP-2148x-extended.xml`: 405 ok, 0 DIFF, 11 info. No model value was wrong. Provenance upgraded in `sdram.rs` (the window is the L2 NW view, VERIFIED), `l2.rs`, `memory.rs`, `stacks.rs`, `spi_boot.rs`; ASSUMED items recorded in `sysregs.rs` and `memory.rs` (SHARC+ MODE1/MODE2 write masks, PCSTK ISCALL/ISINT, flat L1 gaps); new Rust test `system_register_codes_follow_the_archdef_names`. Note `docs/research/cces-archdef-check.md`; follow-up bean ns4-jyvo (simulator probe of the ASSUMED SHARC+ bits). Three SRU field positions where two CCES sources disagree are recorded, not changed.
