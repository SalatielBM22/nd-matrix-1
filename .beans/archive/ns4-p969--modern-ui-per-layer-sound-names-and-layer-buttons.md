---
# ns4-p969
title: 'Modern UI: per-layer sound names and separate select / on-off buttons (#969, #1047)'
status: completed
type: bug
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
---

**Context**: Feedback on #969 (label shows only Piano A; A/B buttons do two jobs) and feature request #1047.

**Higher Goal**: Every layer can be seen and switched from the Modern UI.

**Acceptance Criteria**:
- [x] The preset field names the focused layer's sound
- [x] Layer select and layer on/off are separate buttons (D487)
- [x] The preset browser inspector lists all seven layers

**Out of Scope**: Switching Synth B / C to Sample mode when a sample is picked for them.

## Summary of Changes
Per-layer piano and sample names in the panel state, split layer buttons in the three strips, per-layer inspector rows (`inspector_layers.rs`).
