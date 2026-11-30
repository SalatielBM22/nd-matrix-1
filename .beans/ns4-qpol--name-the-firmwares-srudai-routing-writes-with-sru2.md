---
# ns4-qpol
title: Name the firmware's SRU/DAI routing writes with sru21489.h and the SRU XML
status: todo
type: task
priority: normal
created_at: 2026-11-29T06:13:52Z
updated_at: 2026-11-29T06:13:52Z
parent: ns4-4f1r
---

**Context**: SHARC/include/sru21489.h and System/SourceGenerators/SRU/ADSP-21489-sru.xml define the signal numbers of the DAI/DPI signal-routing unit. The census of non-SRAM accesses (AccessLog) shows the firmware's writes to the SRU registers; decode them into named routes (SPORT to ASRC to pins) to check how the audio paths are wired.

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [ ] list of SRU register writes of the SY1SY2 and SMP images (counts and values only, no firmware bytes, D128) decoded to signal names
- [ ] AccessLog or the device store labels them; any wrong assumption in the model is fixed with a test
- [ ] docs/research note

**Out of Scope**: firmware bytes or disassembly in the repository

**Summary of Changes**: (fill in on completion)
