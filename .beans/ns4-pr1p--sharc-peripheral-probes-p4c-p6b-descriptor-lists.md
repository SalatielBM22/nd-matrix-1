---
title: SHARC peripheral probes P4c / P6b (descriptor lists, peek-port timing)
status: in-progress
type: task
---

## Context
`sharc-chip-identity.md` s7 probes; `periph/dma.rs` descriptor word count was ASSUMED.

## Higher Goal
LLE and native core match the firmware; promote ASSUMED peripheral behaviour with reproducible checks.

## Acceptance Criteria
- [x] P4c descriptor-list probe on the 21573 simulator, dump and tests committed
- [x] `dma.rs` tag EMPIRICAL (D372)
- [ ] Peek-port fetch timing measured (open)

## Out of Scope
SPI2 silicon behaviour, 21571 simulator (no peripheral model).

## Summary of Changes
Probes P4c and P6b, research note update, D372.
