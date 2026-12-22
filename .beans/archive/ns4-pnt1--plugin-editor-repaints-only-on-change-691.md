---
# ns4-pnt1
title: 'Plugin editor repaints only on change (#691)'
status: completed
type: bug
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
The plugin editor painted about 64 times a second while idle, on the host's UI thread, with vsync.

## Higher Goal
An open, idle editor does not slow the DAW.

## Acceptance Criteria
- [x] Idle editor frames are skipped, changes paint on the next tick
- [x] Screenshots match the previous build
- [x] Decision and spec updated
- [ ] Checked in a DAW on Windows (not available)

## Out of Scope
- The standalone eframe app, the cost of the egui pass itself

## Summary of Changes
- `RepaintFilter` in vendored `egui-baseview` (D443).
