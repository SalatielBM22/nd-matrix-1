---
# ns4-98f3
title: 'Firmware: decode EQ index math at 0x1be108 and SHARC biquad table form (0x2f730c)'
status: todo
type: task
created_at: 2026-11-12T01:46:47Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-trkb
---

## Context
ARM sender at 0x1be108 derives a table index with soft-float double math and ships rows to the SHARC. No DSP image found in bank0/bank1 CODE (docs/OPEN-QUESTIONS.md).

## Higher Goal
Replace ASSUMED LP24/HP24 and shelf topology with firmware-derived coefficients.

## Acceptance Criteria
- [ ] Decode double constants (65.0, 24.0, ...) into idx formula
- [ ] Determine row groups A,B,A',B',C,C' meaning (LP24/HP24 sections?)
- [x] Locate DSP image or SPI-flash source

## Out of Scope
Full SHARC emulation.

2026-12-23: `0x2f730c` is not the Amp EQ or LP24 / HP24 source; its sends go to PNO core 2 and ORG cores ([fx-eq-words](../docs/research/fx-eq-words.md) s5), and LP24 / HP24 are already firmware ports (D188, default since D325), so the Higher Goal for them is met. The `0xC01BE108` reader is also listed as a sample preset `\0sty` sender to the same DM words ([sample-style-chunk](../docs/research/sample-style-chunk.md), object `+0x1C8` = `sty` byte 89). That the group selector `[r0 + 0x1C8]` is that byte is a reading of the two notes, not run. Remaining: the idx formula from the double constants, what the three row groups are, and the stage that reads them.
