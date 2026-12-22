---
# ns4-arpd
title: 'Arp RANGE law: panel ranges land on the ARM positions (OQ71)'
status: completed
type: bug
created_at: 2026-12-22T07:10:00Z
updated_at: 2026-12-22T07:10:00Z
---

## Context
Under `--synth-arp-range-law` a range set on the panel was converted on the old thirds scale: 2 octaves played one extra note.

## Higher Goal
The opt-in firmware arpeggiator plays the firmware's pool.

## Acceptance Criteria
- [x] Failing test first, then fixed
- [x] Default unchanged (flag off keeps the old conversion)
- [x] OQ71 closed with the firmware answer

## Out of Scope
Flipping the default; measuring the hardware dial detents.

## Summary of Changes
`range_raw_of_thirds`, spec, research note, OQ71 removed.
