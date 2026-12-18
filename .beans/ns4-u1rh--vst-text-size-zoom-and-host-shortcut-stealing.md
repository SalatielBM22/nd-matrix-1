---
# ns4-u1rh
title: 'VST: text size zoom and host shortcut stealing'
status: completed
type: bug
priority: normal
created_at: 2026-12-18T00:53:38Z
updated_at: 2026-12-18T01:10:53Z
---

## Context
In the VST editor, the Modern UI text size (egui zoom) did not apply correctly and Ctrl chords reached the editor from the DAW.

## Higher Goal
VST editor behaves like the standalone app.

## Acceptance Criteria
- [x] egui-baseview honours the egui zoom factor
- [x] resize handle converts zoomed points to window pixels
- [x] text size persists across editor opens
- [x] Ctrl+S/K/+/-/0 are not handled in the plugin editor

## Out of Scope
FX mapping; the unreproduced 'UI changes by itself' report beyond the shortcut cause.

## Summary of Changes
See PR.
