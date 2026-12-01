---
# ns4-9dsz
title: Extend the ADSP-2157x header checks to the remaining register blocks
status: completed
type: task
priority: low
created_at: 2026-11-29T06:13:56Z
updated_at: 2026-12-01T12:46:14Z
parent: ns4-4f1r
---


**Context**: PR #750 checked the SEC, SPI2 and DMA constants of periph/sc57x.rs, spi2.rs and dma.rs against ADSP_21571_device.h and ADSP_21571.h. Other blocks the FX, PNO and ORG images touch (CGU, RCU, TRU, L2/LP1 windows) are unchecked.

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [x] tools/check_cces_*.py or unit-test tables for each remaining block (`tools/check_cces_blocks.py`)
- [x] differences fixed or recorded (none found; field layouts moved from ASSUMED to VERIFIED)

**Out of Scope**: peripheral timing (not measurable on the simulator)

**Summary of Changes**
- `tools/check_cces_blocks.py` (+ `tools/tests/test_check_cces_blocks.py`): 71 comparisons of the model's CGU, RCU, TRU, LP1, SPORT/SPI2/LP1 DMA (base, TRU ids, SEC ids) and L2 constants with the CCES 2.12.1 headers and `ADSP-21571.ldf`; 0 differences.
- `docs/research/cces-block-header-check.md`: results; `CGU0_CTL`/`CGU0_DIV` field layouts now VERIFIED (`audio-clock.md`, `audio_clock.rs`), `l2.rs` cites the 21571 ldf.
- No model behaviour changed.
