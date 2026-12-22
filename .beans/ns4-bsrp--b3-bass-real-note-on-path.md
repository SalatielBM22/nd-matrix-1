---
# ns4-bsrp
title: 'B3 Bass rows: the real note-on does not use the organ records'
status: completed
type: research
priority: normal
created_at: 2026-12-22T19:00:00Z
updated_at: 2026-12-22T19:00:00Z
---

## Context
The remaining B3 Bass rows assume the captured tables are what the instrument writes. OQ90 said a real note-on calls other items.

## Higher Goal
The Bass stage matches the firmware.

## Acceptance Criteria
- [x] Reproducible run: which organ records drive a real note-on, B3 as control
- [x] ROADMAP, spec, OQ90 and research say what blocks the Bass rows

## Out of Scope
Finding the items' level source and recapturing the tables (next step of OQ90).

## Summary of Changes
`tools/arm_bass_real_path.py` and test; docs.
