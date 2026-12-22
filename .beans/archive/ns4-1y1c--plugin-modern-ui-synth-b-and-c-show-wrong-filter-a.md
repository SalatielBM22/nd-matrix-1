---
# ns4-1y1c
title: 'Plugin Modern UI: Synth B and C show wrong filter and envelope knobs'
status: completed
type: bug
created_at: 2026-12-22T05:14:19Z
updated_at: 2026-12-22T05:14:19Z
---

## Context
The plugin has one synth filter and envelope parameter set for all three layers, but the Modern UI copied it only into layer A, so B and C showed the panel defaults (2.4k / 30% / 20% instead of 2.5k / 20% / 0%).

## Higher Goal
The editor shows what the engine uses.

## Acceptance Criteria
- [x] B and C show the shared cutoff, resonance, drive, attack, decay and release
- [x] A layer owned by a loaded program keeps the program's values
- [x] Unit test and docs/specs/daw-plugin.md updated

## Out of Scope
Per-layer filter and envelope parameters.

## Summary of Changes
`sync_modern_from_params` moved to `editor/readback_modern.rs`; it now copies the shared filter and envelope into `synth_view`.
