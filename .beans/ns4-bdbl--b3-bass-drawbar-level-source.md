---
# ns4-bdbl
title: 'B3 Bass: where the 16 and 8 foot drawbar levels come from'
status: completed
type: research
priority: normal
created_at: 2026-12-22T19:10:00Z
updated_at: 2026-12-22T19:10:00Z
---

## Context
A real B3 Bass note-on calls two items of its own (ns4-bsrp). Their level source was not found (OQ90).

## Higher Goal
The Bass stage matches the firmware.

## Acceptance Criteria
- [x] The routine that writes the item levels is named and runs in the harness
- [x] The edits that feed it are named
- [x] What each of the 8 levels follows, and which weight word it drives
- [x] OQ90, research, spec and ROADMAP say the result

## Out of Scope
Recapturing the Bass tables and porting the path.

## Summary of Changes
`tools/arm_bass_drawbars.py` and test. `arm_bass_real_path.py` calls `+0x10` the item's high key, not a level word. Docs.
