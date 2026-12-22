---
# ns4-fsp1
title: 'Piano: the LLE cannot yet judge release or level-dependent effects'
status: todo
type: task
priority: normal
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-22T12:00:00Z
parent: ns4-lle1
---

## Context
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22): 79 piano-only programs compare with a dry colour median of 2.4 dB, inside the 4 dB limit. The rest cannot be judged:

| Limit | Evidence |
|---|---|
| Release | the LLE level rises after note off (`Felt Upright`, -28 to -22 dBFS), so tail gaps and the pedals are not comparable |
| Tap | `--smp-bus-tap` is a unity stand-in; wah, compressor and amp see the wrong level (8 of the 10 `effects` programs) |
| Firmware routing | piano reaches the host with peak 0 |

## Higher Goal
A piano oracle good enough to measure tail, pedals and effect drive.

## Acceptance Criteria
- [ ] A piano run decays after note off
- [ ] The piano signal reaches the host through the post stage the images use
- [ ] The census piano rows are rerun

## Out of Scope
Native piano engine changes without that evidence.

## Summary of Changes
None yet.
