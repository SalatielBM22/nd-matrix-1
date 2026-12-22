---
# ns4-ux3k
title: Synth unison weights carry the firmware stage gain
status: completed
type: bug
created_at: 2026-12-22T09:00:00Z
updated_at: 2026-12-22T09:00:00Z
---

## Context
`--synth-unison-weights` raises programs by up to 6 dB and clips one in the factory sweep
(`docs/research/optin-batch-measurement.md`).

## Higher Goal
Verified firmware words reach the render with all their factors, so the switch can later become a
default.

## Acceptance Criteria
- [x] Cause found: `P[16]` is 0.25 / sqrt(2) at Unison 2 and 3
- [x] Checked against four LLE renders (Unison 0..3)
- [x] Opt-in only; default `render_hash` bit-identical
- [x] Unit tests
- [ ] 17-clip guard (needs the owner's clips)

## Out of Scope
Default flips; Sample unison; the D194 rows and clip table.

## Summary of Changes
`synth_tables::unison_voice_gain`, `synth/render.rs`, research note `synth-unison-loudness.md`,
spec and ROADMAP.
