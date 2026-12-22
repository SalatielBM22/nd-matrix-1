---
# ns4-opr7
title: Organ option switches make no allocation or lock on the audio thread
status: completed
type: bug
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
`FirmwareOptions::apply_exact` runs in the audio callback. With an OS update file named, switching the B3 wheel law, key weights, percussion weights or the Farfisa / B3 Bass / B3 stages read the image cache (mutex), and built stages there (the review note of #1175; D483 left it open).

## Higher Goal
No heap allocation, lock or file read in the audio callback.

## Acceptance Criteria
- [x] A switch on a reserved engine makes 0 allocator calls (test fails without the change)
- [x] Layer Init keeps the parts, so a later switch is free too
- [x] Default output unchanged (`render_hash`)

## Out of Scope
The 1.1 s the first reservation takes with a file named (one read per table kind).

## Summary of Changes
`organ/firmware_parts.rs` (new), `reserve_audio_stages`, `swap_engine_owned`, the six setters, `no_alloc_organ_parts.rs`, spec `program-handoff.md`, decision.
