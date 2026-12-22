---
# ns4-pq7u
title: Piano opt-in sample scales pair with their gain unit
status: completed
type: bug
created_at: 2026-12-22T08:00:00Z
updated_at: 2026-12-22T08:00:00Z
---

## Context
`--piano-slew-fw` moved the render by about -14 dB and `--firmware-piano-chain` added 22 clipping
programs in the factory sweep (`docs/research/optin-batch-measurement.md`).

## Higher Goal
Verified firmware values reach the render in the unit they were verified in, so the switches can
later become defaults.

## Acceptance Criteria
- [x] Cause found and checked against the LLE at four velocities
- [x] Fix is opt-in only; default `render_hash` bit-identical
- [x] Unit tests for the new module
- [ ] 17-clip guard (needs the owner's clips)

## Out of Scope
Default flips; the extra voice the default engine plays; the 5 dB LLE host gap (D358).

## Summary of Changes
`piano/smp_unit.rs`, `extra_voice.rs`, research note `piano-optin-consumer-scales.md`, spec and
ROADMAP.
