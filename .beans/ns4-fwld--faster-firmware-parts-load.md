---
# ns4-fwld
title: 'Cut the start-up cost of the firmware organ parts'
status: completed
type: task
priority: normal
created_at: 2026-12-22T22:30:00Z
updated_at: 2026-12-22T22:30:00Z
---

## Context
Since D1200 an engine with an OS update file named builds the firmware organ tables and stages up front: about 1.1 s for the first engine.

## Higher Goal
Opting into the firmware parts does not make the program slow to start.

## Acceptance Criteria
- [x] The reservation is under 0.1 s on v1.66 and v1.68 (1.07 s to 59 ms and 70 ms)
- [x] Same images (fingerprint guard), `render_hash` unchanged
- [x] The update file's bytes are not kept after set-up (D22)

## Out of Scope
The file read by the other users of the update file (UI fonts, wave tables).

## Summary of Changes
`dsp_image/shared.rs` (one unpack per set-up), one-pass tag scan in `firmware/parse.rs`, `dsp_image/dm_hash.rs` (written offset before a search).
