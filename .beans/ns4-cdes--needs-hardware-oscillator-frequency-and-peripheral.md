---
# ns4-cdes
title: 'Needs hardware: oscillator frequency and peripheral timing (not measurable in CCES)'
status: draft
type: task
priority: deferred
created_at: 2026-11-29T05:42:55Z
updated_at: 2026-11-29T05:42:55Z
parent: ns4-4f1r
---

**Context**: The CCES 21571 simulator has no peripheral model (SEC, MDMA, SPI2, DMA, SPORT, CGU read as 0). The 22.222 MHz CLKIN (fCCLK = 18 x CLKIN, PLLM/PLLD/INDIV VERIFIED) and peripheral timing need a board or a recording. Parked so the CCES epic can close.

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [ ] measure CLKIN/CCLK on a SY1SY2 or SMP chip, or find a recording that shows it
- [ ] peripheral timing assumptions listed in docs/research/sharc-chip-identity.md section 6 checked

**Out of Scope**: anything doable in CCES

**Summary of Changes**: (fill in on completion)
