---
title: SHARC SPORT audio DMA model and sharc-org --sc57x
status: in-progress
type: task
---

## Context
SPORT channels were register-only; D353 descriptors address both cores through the global map.

## Higher Goal
LLE and oracle move the audio words the firmware descriptors describe.

## Acceptance Criteria
- [x] Opt-in SPORT DMA (one unit per clock) with the global core memory view
- [x] Tests with the D353 transmit and receive descriptors
- [x] `sharc-org --sc57x CORE --sport-dma`
- [ ] Chip to chip wire in the LLE engine, run on real images (open)

## Out of Scope
Wire-clock pacing, DAI/SRU routing.

## Summary of Changes
`periph/sport.rs`, `Channel::pump_unit`, `Sc57x::sport_clock`, `Core` wrappers, `sharc-org` options, D364.

## 2026-12-23
The engine now moves audio between chips along the DMA descriptors (`nord_lle::fw_route`, opt-in `--fx-routing firmware`, D482, run on real images), by copying transmit halves at pass granularity. It does not use this SPORT DMA model (D364 follow-up), so the box stays open for that or for a decision that D482 replaces it.
