---
# ns4-xawx
title: Effect routines still not compared on the SHARC+ simulator
status: todo
type: task
created_at: 2026-12-22T04:07:55Z
updated_at: 2026-12-22T04:07:55Z
parent: ns4-trkb
---

## Context
docs/research/sharc-fx-sim-diff.md compared the effect routines; four items are left.

## Higher Goal
Every effect routine confirmed bit for bit against the ADI simulator (CCES trial limits this, see ns4-4f1r).

## Acceptance Criteria
- [x] Multi-tap reverb 0x120FDB: runs with `CBUFEN` set and edited tap words; FX 2 and FX 1 exact (D1110)
- [x] PNO spin 0x124232 case 2: returns with `CBUFEN` set (24 of 24 exact)
- [ ] PNO multi-tap reverb 0x120DFF: differs in 12 of 12 cases, find why
- [ ] Piano multi-tap reverb 0x1211C1: build a scenario and compare
- [x] Spring reverb: build a scenario and compare (24 of 24 exact)
- [ ] Flagged tap words: what the hardware does with the `+-0x40000000` modify words the multi-tap rows remove
- [ ] SIMD system registers: measure `STKYy` to `STKYx`, immediate loads of `ASTATy` / `STKYy`, `USTAT` moves and memory loads
- [ ] ADSP-21489 circular buffers: its simulator matches the model in 338 of 400 probe cases, find its rule

## Out of Scope
Peripheral timing.

## Summary of Changes
Spring reverb, PNO spin and both FX multi-tap reverb copies exact. SHARC+ circular-buffer bounds fixed (D1110). PNO multi-tap copy and the piano wrapper are left (docs/research/sharc-fx-sim-diff.md).
