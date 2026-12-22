---
# ns4-bk7q
title: 'Organ B3 Bass: key tables per drawbar and percussion harmonic, G law'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context

ROADMAP 7b.3 B3 Bass item: the opt-in stage used the `888888888` key tables for every setting.

## Higher Goal

The native core matches the firmware, with the ARM and DSP code as the oracle.

## Acceptance Criteria

- [x] Stage follows drawbars and percussion harmonic, from ARM captures
- [x] `G` law matches the ARM over the 85 keys
- [x] Default render unchanged

## Out of Scope

Voice records per drawbar group, key-up `G` resync, voice record jitter, real time budget, hardware clip, default decision.

## Summary of Changes

D466, research `organ-bass-key-tables.md`.
