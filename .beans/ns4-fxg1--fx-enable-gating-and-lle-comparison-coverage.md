---
# ns4-fxg1
title: 'FX: enable gating and LLE-against-native comparison coverage'
status: completed
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-trkb
---

## Context
ROADMAP 7b.4: enable gating and the command consumer were open (`fx-contexts.md` s7), and some effects had no oracle comparison.

## Higher Goal
Native core matches the firmware, the oracle is the reference.

## Acceptance Criteria
- [x] Enable gating and consumer identified by run (`docs/research/fx-enable-gating.md`, D470)
- [x] Type ids swept with effects enabled
- [x] Coverage table (`docs/research/fx-lle-coverage.md`) and three missing types measured

## Out of Scope
Engine-to-FX routing, compressor response wiring (PR 1013), default changes.

## Summary of Changes
`tools/fx_enable.py`, three `fx_vs_oracle.py` families, `fx_live_native reverb0 --ty 1`, two research notes.
