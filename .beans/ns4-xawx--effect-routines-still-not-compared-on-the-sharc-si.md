---
# ns4-xawx
title: Effect routines still not compared on the SHARC+ simulator
status: todo
type: task
created_at: 2026-12-22T04:07:55Z
updated_at: 2026-12-23T02:32:46Z
parent: ns4-trkb
---

## Context
docs/research/sharc-fx-sim-diff.md compared the effect routines; four items are left.

## Higher Goal
Every effect routine confirmed bit for bit against the ADI simulator (CCES trial limits this, see ns4-4f1r).

## Acceptance Criteria
- [x] Multi-tap reverb 0x120FDB: runs with `CBUFEN` set and edited tap words; FX 2 and FX 1 exact (D1110)
- [x] PNO spin 0x124232 case 2: returns with `CBUFEN` set (24 of 24 exact)
- [x] PNO multi-tap reverb 0x120DFF: exact; the scenario had not set its tap lists at PM 0x95000
- [x] Piano multi-tap reverb 0x1211C1 / PNO 0x120FE5: exact
- [x] Spring reverb: build a scenario and compare (24 of 24 exact)
- [ ] Flagged tap words: what the hardware does with the `+-0x40000000` modify words the multi-tap rows remove (not decidable on the simulator: the load stalls it; needs silicon)
- [x] SIMD system registers: measured and fixed (D1138)
- [x] ADSP-21489 circular buffers: rule found and in the model (800 of 800 random, 595 of 600 boundary cases; the 5 left have `L > 0x80000000`)

## Out of Scope
Peripheral timing.

## Summary of Changes
Every effect routine compared. SHARC+ circular-buffer bounds (D1110) and SIMD system-register pairs (D1138) fixed. The 21489 circular-buffer rule is found. Left: the flagged tap words (needs silicon).

2026-12-22: the multi-tap reverb port follows the unsigned bounds, not D1110; the difference is audible (`docs/research/fx-rvbmulti-bounds.md`). Owner decision pending.

2026-12-23: the signed bounds are now in the port as an opt-in, `--fx-reverb-sharc-bounds`, off by default (D1243, PR 1243). The default still follows the unsigned bounds. The flagged tap words still need silicon.
