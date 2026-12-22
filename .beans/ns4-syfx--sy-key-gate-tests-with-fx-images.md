---
# ns4-syfx
title: sy-key gate tests fail with FX images in NS4_LLE_DIR
status: completed
type: bug
created_at: 2026-12-22T14:00:00Z
updated_at: 2026-12-22T15:00:00Z
---

## Context
Three firmware-gated tests in `sample_layer_gate.rs` and `sy_pitch_writer.rs` failed on `main` with local v1.66 images. CI skips them.

## Higher Goal
The tests give the same verdict whichever optional chip images the directory holds.

## Acceptance Criteria
- [x] Cause found and shown: the tests read SY properties from the host, behind FX1 when `FX/` is present
- [x] All nine tests of the two files pass with `FX/`, without it, and with `boot_log.jsonl`
- [x] FX1 path checked against the documented gain, with a negative control
- [x] Evidence in `docs/research/golden-audio.md` s27

## Out of Scope
Model, render or golden pin changes; tracing the FX1 gain slew; the stale "SY and SMP stay empty" note in `golden-audio.md` s2.

## Summary of Changes
- SY level and DC assertions read the SY chip tap; the host is checked as SY bit for bit (no FX) or as the FX1 gain times SY (FX).
- `docs/research/golden-audio.md` s27.
