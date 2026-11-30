---
# ns4-9dsz
title: Extend the ADSP-2157x header checks to the remaining register blocks
status: todo
type: task
priority: low
created_at: 2026-11-29T06:13:56Z
updated_at: 2026-11-29T06:13:56Z
parent: ns4-4f1r
---

**Context**: PR #750 checked the SEC, SPI2 and DMA constants of periph/sc57x.rs, spi2.rs and dma.rs against ADSP_21571_device.h and ADSP_21571.h. Other blocks the FX, PNO and ORG images touch (CGU, RCU, TRU, L2/LP1 windows) are unchecked.

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [ ] tools/check_cces_*.py or unit-test tables for each remaining block
- [ ] differences fixed or recorded

**Out of Scope**: peripheral timing (not measurable on the simulator)

**Summary of Changes**: (fill in on completion)
