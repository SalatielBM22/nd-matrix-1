---
# ns4-ldop
title: 'Measure the Leslie drum Doppler; close the superseded gate rows'
status: completed
type: task
priority: normal
created_at: 2026-12-22T18:00:00Z
updated_at: 2026-12-22T18:00:00Z
---

## Context
The D148 / D155 follow-ups mostly hunted the installer of `0x1256AD`, found since (D312). The ring-DMA row predates the FIR0 model (D304, D360). The drum Doppler had not been measured.

## Higher Goal
Open rows are open only when something is unknown.

## Acceptance Criteria
- [x] `leslie_probe` measures frequency modulation, with tests
- [x] Which speed word drives the low band is answered
- [x] Stale Leslie and ring-DMA rows corrected

## Out of Scope
A second hardware clip; changing `ROTARY_CROSSOVER_HZ`.

## Summary of Changes
`nord-tools` `leslie_probe` (lib and bin), data file, `leslie-gate.md`, `leslie-paths.md`, ROADMAP, audio-remaining.
