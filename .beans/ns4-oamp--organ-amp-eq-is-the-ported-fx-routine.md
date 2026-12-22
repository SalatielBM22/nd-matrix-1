---
# ns4-oamp
title: Organ Amp EQ and LP24 / HP24 are the ported FX routines
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The roadmap still listed organ unit EQ routines to port, and the organ unit's routine layout was ASSUMED.

## Higher Goal
The native core matches the firmware.

## Acceptance Criteria
- [x] The organ copy of the Amp routines is located and compared by bytes (`tools/organ_amp_copies.py`)
- [x] The organ Amp EQ words are compared with the piano words (test on committed data)
- [x] Docs that said otherwise are corrected

## Out of Scope
Mod 1 / Mod 2 organ copies, hardware comparison, any default change.

## Summary of Changes
New tool, two test files, research note `organ-amp-copies`, corrections in `amp-types-789`, `fx-eq-words`, `fx-type-map`, `organ-preamp-search` and the roadmap. No engine change.
