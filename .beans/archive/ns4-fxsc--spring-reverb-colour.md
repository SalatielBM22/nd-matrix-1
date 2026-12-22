---
# ns4-fxsc
title: 'Spring reverb colour Dark / Bright (opt-in)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T14:00:00Z
updated_at: 2026-12-22T14:00:00Z
---

## Context
The firmware Spring reverbs ignored `kRvbColor` Dark and Bright (OQ21c, census row 8).

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Colour words captured and placed in the `FwReverb` context
- [x] Port equals the `sharc-fx` oracle
- [x] Opt-in; default unchanged (`render_hash`)

## Out of Scope
Default flip. Hardware tail clip.

## Summary of Changes
- `FirmwareFx::spring_color`, `Reverb::set_color`, generated `COLOUR_WORDS`, four oracle golden cases, [fx-reverb-spring-color](../../docs/research/fx-reverb-spring-color.md).
