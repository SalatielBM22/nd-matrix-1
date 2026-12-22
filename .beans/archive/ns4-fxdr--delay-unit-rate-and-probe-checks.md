---
# ns4-fxdr
title: 'Delay ports: unit frame rate of the line meters, cleared Analog state, strict probes'
status: completed
type: bug
priority: normal
created_at: 2026-12-22T19:00:00Z
updated_at: 2026-12-22T19:00:00Z
---

## Context
Follow-up of the merged delay line and Analog mode ports. The line meters used the synth frame rate on piano and organ units, the Analog low-pass kept its state through Digital mode, and the probes could report success on a failed capture.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Meter decay and ratio smoothing converted at the unit's frame rate (test fails without it)
- [x] Digital mode leaves no Analog filter state (test fails without it)
- [x] Probes fail on a capture fault, a missing word or a non-finite table entry
- [x] Opt-in only; default unchanged (`render_hash`)

## Out of Scope
Default flip. The two frame call on every unit, still ASSUMED.

## Summary of Changes
- `fx/fw_delay_line.rs`, `fx/fw_delay_analog.rs`, `fx/delay.rs`, `tools/fx_delay_analog.py`, `tools/fx_delay_fb_words.py`, `tools/arm_edit_capture.py`.
