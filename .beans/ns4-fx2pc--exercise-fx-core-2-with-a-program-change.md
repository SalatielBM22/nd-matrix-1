---
# ns4-fx2pc
title: Exercise FX core 2 with a program change
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context

No run of the firmware FX routing (D1106) had put audio into FX core 2.

## Higher Goal

The LLE as an oracle for full sound with effects.

## Acceptance Criteria

- [x] A reproducible run where FX core 2 returns audio
- [x] A control run where it does not

## Out of Scope

Organ program reverb, the FX frame rate (OQ89), a switch between two stored programs.

## Summary of Changes

`lle_engine_run --pc TICK:PROGRAM`; [lle-fx-routing](../docs/research/lle-fx-routing.md) section 7.
