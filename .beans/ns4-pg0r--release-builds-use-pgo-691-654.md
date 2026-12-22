---
# ns4-pg0r
title: "Release builds use PGO; LTO measured and rejected (#691, #654)"
status: in-progress
type: task
priority: normal
created_at: 2026-12-22T06:00:00Z
updated_at: 2026-12-22T06:00:00Z
---

## Context
The worst `ns4 bench` scenario is over the 2.667 ms block deadline (#691, #654). The release profile was never tuned.

## Higher Goal
Heavy presets render faster with unchanged sound.

## Acceptance Criteria
- [x] Baseline, thin, fat, `codegen-units = 1` and PGO measured (mean, p99, instructions, build time, size)
- [x] `ns4 bench` and `render_hash` output identical to the baseline
- [x] PGO trains on synthetic programs only and reaches CLI, GUI, standalone and plugin (Linux)
- [x] Release workflow dry run passes on Linux, Windows and macOS (run 50997410375)
- [ ] LLE engine measured with PGO (needs local firmware files)

## Out of Scope
Engine render loop changes, panic strategy, `[profile.release]`.

## Summary of Changes
`tools/pgo_release.py`, `release.yml`, `docs/research/release-lto-pgo.md`, D1127 (PR #1127), `docs/RELEASING.md`.
