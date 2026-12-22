---
# ns4-p9gd
title: 'Perf: drop the 17 MB reverb whole-page table (#691)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
`PageMap::whole_page` (ns4-r7vb) costs about 17 MB and buys no measurable time.

## Higher Goal
Lower memory at unchanged speed and output.

## Acceptance Criteria
- [x] Hashes of the five `ns4 bench` scenarios and of `fx_reverb_speed` unchanged
- [x] Memory and speed measured before and after

## Out of Scope
- The 6 MB candidate page table

## Summary of Changes
Removed the table. Numbers in `docs/research/fw-reverb-speed.md`.
