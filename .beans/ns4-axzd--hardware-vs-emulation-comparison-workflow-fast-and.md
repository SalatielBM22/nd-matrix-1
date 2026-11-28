---
# ns4-axzd
title: Hardware vs emulation comparison workflow (fast and LLE vs clip)
status: in-progress
type: task
created_at: 2026-11-28T23:07:53Z
updated_at: 2026-11-28T23:07:53Z
parent: ns4-trkb
---

## Context
The fast engines should match the exact LLE render and the real keyboard. audio_compare (ns4-a7cq) scores two renders; nothing ran a hardware clip through both engines.

## Higher Goal
One documented command gives each fast-engine change a distance to the hardware clip and to the exact render.

## Acceptance Criteria
- [x] Inventory of local real-hardware audio
- [x] tools/hw_compare.py (+ core, tests): clip, fast render, LLE render, resample, score
- [x] docs/research/hardware-comparison.md: procedure, lossy-clip metrics, results, controlled recording spec
- [x] Run on 4 segments (piano, organ, synth lead, pad)
- [ ] LLE rows scored (blocked: LLE renders silence, ARM key-flag writer missing)

## Out of Scope
Making the LLE engine audible; golden digest tests (cloud session); any engine or constant change.

## Summary of Changes
See the PR.
