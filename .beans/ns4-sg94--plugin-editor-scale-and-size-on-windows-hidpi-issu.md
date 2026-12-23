---
# ns4-sg94
title: Plugin editor scale and size on Windows HiDPI (issue 994)
status: in-progress
type: bug
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-23T00:00:00Z
---

## Context

Issue #994: on a 300 % 4K display the plugin editor is tiny in Sandyne and clipped in Ableton Live with auto-scale off.

## Higher Goal

The plugin editor looks like the standalone app in any host.

## Acceptance Criteria

- [x] Without a host content scale, render and size at the monitor DPI
- [x] Shrink the window to fit the monitor work area
- [x] Unit tests for the rules
- [x] Say why the editor is blurry when Windows enlarges it (auto-scale on) and how to fix it
- [ ] Checked on Windows in Ableton Live (auto-scale on and off) and Sandyne

## Out of Scope

Linux scale detection, host-driven resizing.

## Summary of Changes

`vendor/nih_plug_egui` (`dpi.rs`, `editor.rs`, `lib.rs`), D502, `docs/specs/daw-plugin.md`. Follow-up: `editor/stretch_notice.rs` in `nord-plugin`.
