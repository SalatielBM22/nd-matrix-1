---
# ns4-syta
title: Synth ASSUMED tags the firmware can answer
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context

Follow-up to D490: remaining ASSUMED tags in `crates/nord-core/src/synth`.

## Higher Goal

A native Rust core that matches the firmware.

## Acceptance Criteria

- [x] Clock divisions checked against the ARM grid tables, with a test
- [x] Tags settled by D237 / D276 corrected
- [ ] Glide law (no reader found in idle passes)
- [x] Arpeggiator RANGE law for all 128 raws, opt-in (D1083)

## Out of Scope

Sample pitch entry `e`; defaults; the other ASSUMED tags of the synth files.

## Summary of Changes

`tools/arp_grid_tables.py`, data CSV, retags, audit follow-up section.
