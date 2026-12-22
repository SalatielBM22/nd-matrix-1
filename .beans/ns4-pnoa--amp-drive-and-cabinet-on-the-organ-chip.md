---
# ns4-pnoa
title: 'Amp drive and cabinet on the organ chip (PNO lane)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T17:00:00Z
updated_at: 2026-12-22T17:00:00Z
---

## Context
The D158 compare could not install the Amp drive and cabinet in the live FX chain.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Organ chip drive and cabinet copies run in the oracle against the port's goldens
- [x] Stale "not runnable" rows corrected

## Out of Scope
Cabinet routine B of the synth units. Default changes.

## Summary of Changes
- `tools/fx_amp_pno.py` and test; `docs/research/fx-amp-pno-lane.md`.
