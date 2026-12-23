---
# ns4-r8vq
title: 'Faster releases: pinned cargo-about binary'
status: in-progress
type: task
priority: normal
created_at: 2026-12-23T02:20:00Z
updated_at: 2026-12-23T02:20:00Z
---

## Context
Every release build job compiled `cargo-about` (115 to 160 s on v0.1.16) because its cache never hit.

## Higher Goal
Shorter time from tag push to published release.

## Acceptance Criteria
- [x] Release downloads the pinned upstream binary and verifies its sha256
- [x] Tests cover the digest check and the version pin
- [x] Release timings and proposals recorded in `docs/research/ci-speed.md`
- [ ] A dry run or release shows the step on all three runners

## Out of Scope
PGO, CI triggers, runner size (proposals only).

## Summary of Changes
`release.yml`, `tools/tests/test_release_cargo_about.py`, `docs/RELEASING.md`, `docs/research/ci-speed.md`.
