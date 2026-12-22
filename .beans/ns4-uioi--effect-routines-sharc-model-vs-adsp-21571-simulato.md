---
# ns4-uioi
title: 'Effect routines: SHARC model vs ADSP-21571 simulator'
status: completed
type: task
created_at: 2026-12-22T04:07:54Z
updated_at: 2026-12-22T04:07:54Z
parent: ns4-trkb
---

## Context
The effect routines of the DSP images had never been compared with the ADI simulator.

## Higher Goal
The native core matches the firmware with LLE as the oracle.

## Acceptance Criteria
- [x] Covered routines listed; uncovered ones run on simulator and model
- [x] Model gaps fixed with a failing test first
- [x] Research note, decision, spec and roadmap updated

## Out of Scope
Peripheral timing; audio default changes.

## Summary of Changes
SIMD system-register gap fixed (D1095). Table and limits in docs/research/sharc-fx-sim-diff.md.
