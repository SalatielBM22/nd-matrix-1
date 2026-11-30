---
# ns4-c3lg
title: Find what triggers the sound select on a program recall (OQ49)
status: todo
type: task
created_at: 2026-11-29T06:03:58Z
updated_at: 2026-11-29T06:03:58Z
parent: ns4-lle1
blocked_by:
    - ns4-gqyu
---

## Context

`bind_library` calls the loader `0xC00C0444` and select `0xC00AAA58` itself. In the Rust boot with a recalled program the firmware never calls them (0 calls, [a52-end-to-end](docs/research/a52-end-to-end.md) s3), and the lookups it makes arrive with storage `0x901CD960`, not the sound volume. The callers of select are not decoded ([piano-sound-load](docs/research/piano-sound-load.md) s2).

## Higher Goal

A program recall binds its sound without the harness calling select, so any piano program renders through the exact LLE.

## Acceptance Criteria

- [ ] Decode the callers of `0xC00AAA58` and of the loader dispatch `0xC00C0444` (static, then a counter run)
- [ ] Say which storage and filesystem hold the factory piano files, and what the firmware's own lookups `0xC0096264` / reads `0xC0094EA0` return for it (capture the return values on the boot's own storage)
- [ ] Either a recall that binds on its own in the Rust boot, or a precise statement of the missing input
- [ ] OQ49 updated or closed; `docs/research/a52-library-bind.md` s3 rewritten

## Out of Scope

- Rendering audio (see the SMP bean).

## Summary of Changes

(fill in when done)
