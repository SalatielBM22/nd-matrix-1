---
# ns4-arpr
title: 'Arp RANGE law: a panel range survives save and reload'
status: completed
type: bug
created_at: 2026-12-22T09:40:00Z
updated_at: 2026-12-22T09:40:00Z
---

## Context
With `--synth-arp-range-law` a 2 octave range saved as raw 42 and reloaded one note larger (review follow-up of ymatrix1/nd-matrix-1#1125).

## Higher Goal
STORE under the opt-in firmware law keeps what the panel shows and what it plays.

## Acceptance Criteria
- [x] Failing tests first, then fixed
- [x] All 10 panel ranges round-trip under the law
- [x] Default unchanged

## Out of Scope
Flipping the default; the GUI program mirror (`synth_tabs.rs`) keeps the old scale.

## Summary of Changes
Law-aware panel decode and encode, `set_arp_range_law`, spec and research note.
