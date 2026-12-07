---
# ns4-hhdw
title: 'Golden harness: audible pno-key and fx-chain (volume event, organ EEPROM)'
status: completed
type: task
created_at: 2026-12-04T16:31:42Z
updated_at: 2026-12-04T16:31:42Z
---

## Context
LLE golden streams were all silent.

## Higher Goal
Core-vs-LLE audio parity needs audible golden output.

## Acceptance Criteria
- [x] Cause proven (missing FX volume event; piano default EEPROM)
- [x] pno-key and fx-chain driven at 2,500+ ticks
- [ ] sy-key, smp-key audible (out of scope)

## Out of Scope
SY and SMP voice start (ARM storage model).

## Summary of Changes
fw.rs sends master_volume_message(127); pno-key and fx-chain boot eeprom-organ.bin; docs golden-audio s6.
