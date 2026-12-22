---
# ns4-p767
title: 'Plugin editor forgets settings and window size; app window drifts with text size (#767)'
status: completed
type: bug
priority: normal
created_at: 2026-12-21T12:00:00Z
updated_at: 2026-12-21T12:00:00Z
---

## Context
GitHub issue #767. The 2026-11-29 fix covered the standalone app only.

## Higher Goal
Reopening the plugin or app keeps the user's setup.

## Acceptance Criteria
- [x] Plugin restores theme, layout, favorites, user presets and merged banks, and saves changes
- [x] A new plugin instance opens at the last window size
- [x] Standalone window size no longer changes with text size

## Out of Scope
Plugin window position (host-controlled). DAW host check.

## Summary of Changes
`editor/prefs.rs` and `modern_ui/shared_prefs.rs` persist and restore the settings; the app saves window rects in logical pixels.
