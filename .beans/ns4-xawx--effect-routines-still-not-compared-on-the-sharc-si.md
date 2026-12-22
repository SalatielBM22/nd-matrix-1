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
- [ ] Multi-tap reverb 0x120FDB: find why it does not return after the call of its core (0x120D8A), then compare
- [ ] PNO spin 0x124232 case 2: find why it does not return (exact on both FX copies)
- [ ] Piano multi-tap reverb 0x1211C1: build a scenario and compare
- [x] Spring reverb: build a scenario and compare (24 of 24 exact)

## Out of Scope
Peripheral timing.

## Summary of Changes
Spring reverb exact. Reverb core stall located: load at 0x120E8C from 0xC00B555C (docs/research/sharc-fx-sim-diff.md). PNO spin case 2 not investigated.
