---
# ns4-psg1
title: 'B3 firmware stage plays the firmware percussion'
status: completed
type: task
priority: normal
created_at: 2026-12-22T16:00:00Z
updated_at: 2026-12-22T16:00:00Z
---

## Context
`--b3-processor on` played no percussion: the image holds percussion level 0 and nothing wrote the block, the window words of the 3rd harmonic or the gate.

## Higher Goal
The opt-in firmware stage matches the firmware.

## Acceptance Criteria
- [x] Block, 3rd harmonic window words and gate written from the layer settings and keys
- [x] First key-down of an idle stage gets a charged envelope
- [x] No allocation on the audio path
- [x] Renders with percussion off unchanged; defaults unchanged

## Out of Scope
Poly percussion; the native weight path (ymatrix1/nd-matrix-1#1175).

## Summary of Changes
`b3_bass_stage.rs`, `b3_fw_stage.rs`, `b3_fw_keys.rs`, `b3_perc_fw::for_each_perc_word`; D1186.
