---
# ns4-ckhc
title: Check memory map and registers against the CCES ArchDef XML (memory, registers, core)
status: todo
type: task
priority: high
created_at: 2026-11-29T06:13:44Z
updated_at: 2026-11-29T06:13:44Z
parent: ns4-4f1r
---

**Context**: System/ArchDef/ADSP-21489-memory.xml, ADSP-21489-registers.xml and ADSP-214xx-core.xml hold the memory segments (address, width), the register list and the core register definitions. Write tools/check_cces_archdef.py (pattern: tools/check_cces_vectors.py, PR #753) comparing them with memory.rs, sdram.rs, sysregs.rs, reg_moves.rs and periph/spi_boot.rs.

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [ ] tool and unit tests (synthetic XML plus the real check when CCES is installed)
- [ ] every difference fixed with a test or recorded as an ASSUMED tag with the reason
- [ ] docs/research note with the result

**Out of Scope**: the ADSP-2157x map (bean for the 21571 headers, PR #750)

**Summary of Changes**: (fill in on completion)
