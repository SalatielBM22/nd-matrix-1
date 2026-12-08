---
# ns4-qpol
title: Name the firmware's SRU/DAI routing writes with sru21489.h and the SRU XML
status: completed
type: task
priority: normal
created_at: 2026-11-29T06:13:52Z
updated_at: 2026-11-29T06:13:52Z
parent: ns4-4f1r
---

**Context**: SHARC/include/sru21489.h and System/SourceGenerators/SRU/ADSP-21489-sru.xml define the signal numbers of the DAI/DPI signal-routing unit. The census of non-SRAM accesses (AccessLog) shows the firmware's writes to the SRU registers; decode them into named routes (SPORT to ASRC to pins) to check how the audio paths are wired.

**Higher Goal**: verify the model against CCES sources and published figures, not only simulator runs.

**Acceptance Criteria**
- [x] list of SRU register writes of the SY1SY2 and SMP images (counts and values only, no firmware bytes, D128) decoded to signal names
- [x] AccessLog or the device store labels them; any wrong assumption in the model is fixed with a test (labels come from `tools/check_cces_sru.py` over `sharc-run --watch` logs; the model has no SRU assumption, so no Rust change)
- [x] docs/research note

**Out of Scope**: firmware bytes or disassembly in the repository

**Summary of Changes**
- `tools/check_cces_sru.py` (+ `tools/tests/test_check_cces_sru.py`, 16 synthetic tests): parses `sru21489.h`, `def21489.h` and `ADSP-21489-sru.xml`, cross-checks the group code tables (239 inputs, 9 groups, 0 code conflicts), and decodes `sharc-run --watch` write logs into named routes.
- `docs/research/sharc-sru-routes.md`: decoded routes of SY1SY2 and SMP. SPORT clock and sync are DAI pin inputs (pins 3/7 on SY1SY2, 5/9 on SMP), no PCG, FLAG12 from DPI pin 13.
- OQ45 (b) and `audio-clock.md` point to the decode; no model change needed (no SRU model exists).
- Follow-up on top of #771 (`docs/research/sharc-sru-model.md`, D273): the register table is generated from CCES into `core/periph/sru_table.rs` (`tools/sru_table.py`, cross-checked against the macro header and the HRM listing), `sharc-run --census` labels SRU registers, `--sru` replays the writes from the hardware reset values and `--sru-csv` writes counts and values. This found one wrong model assumption that #771 reports as absent: the SY1SY2 FIFO index word omits the `0x80000` the ISR adds (`R3`). The default stays plain (D211, D224); the flip is a separate proposal. The `sy` and `smp` presets boot with the SRU reset values; golden `idle` digests unchanged.
