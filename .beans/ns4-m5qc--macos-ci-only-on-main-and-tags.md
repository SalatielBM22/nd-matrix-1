---
# ns4-m5qc
title: 'macOS CI only on main (affected paths) and tags'
status: completed
type: task
priority: normal
created_at: 2026-12-23T03:00:00Z
updated_at: 2026-12-23T03:00:00Z
---

## Context
macOS runners queued for hours and delayed releases (`docs/research/ci-speed.md`).

## Higher Goal
Shorter time from tag push to published release.

## Acceptance Criteria
- [x] Pull requests run no macOS job
- [x] `main` pushes run macOS only for paths that can change its build
- [x] Tags and manual runs run all three
- [ ] Seen on a real pull request and `main` run

## Out of Scope
Cancelling superseded runs, the duplicate tag run, runner size.

## Summary of Changes
`tools/ci_changes.py`, `ci.yml`, their tests, D272 amendment, `AGENTS.md`, `docs/RELEASING.md`.
