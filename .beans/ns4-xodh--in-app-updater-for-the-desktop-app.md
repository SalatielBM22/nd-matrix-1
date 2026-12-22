---
# ns4-xodh
title: In-app updater for the desktop app
status: in-progress
type: feature
created_at: 2026-12-22T05:33:42Z
updated_at: 2026-12-22T05:33:42Z
---

## Context
Releases ship unsigned installers on GitHub; users have to notice and download new versions by hand.

## Higher Goal
The desktop app tells users about a new release and installs it.

## Acceptance Criteria
- [x] Startup check (at most daily), can be turned off
- [x] Download is verified against the release SHA256SUMS.txt before it runs
- [x] Windows installer, macOS pkg and Linux AppImage update in place; other installs link to the release page
- [x] The DAW plugin never checks or updates

## Out of Scope
Code signing, delta updates, silent installs, updating plugins from the AppImage.

## Summary of Changes

`crates/nord-gui/src/update/`, a notice and a Settings, System section in `nd-matrix-1`, spec `docs/specs/app-updater.md`.
Open: decision file (takes the PR number); a real installer run on each OS; how the notice looks in the running app.
