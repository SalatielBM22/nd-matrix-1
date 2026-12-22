---
# ns4-syr7
title: 'LLE assumption audit: SY voice return constants (A12, A13)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The DSP to ARM return model held `ASSUMED` voice constants that the ARM's voice allocation depends on.

## Higher Goal
Only hardware questions left as `ASSUMED` on the LLE audio path.

## Acceptance Criteria
- [x] Constants checked against the SY image and the ARM image by a repeatable tool
- [x] No value or default changed

## Out of Scope
The release bit delay; the other audit rows (topology, keybed, SHARC semantics).

## Summary of Changes
`tools/check_sy_return.py`, retags in `dsp_return.rs` and `live_sy.rs`, section 6 of `lle-assumption-audit.md`.
