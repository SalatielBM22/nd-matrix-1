---
# ns4-a4rs
title: 'Perf: skip the firmware amp stage at rest (#691, #654)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Follow-up of `ns4-f7sk`: the amp stage is the largest cost of a silent chain.

## Higher Goal
Cheaper silent chains without changing any output bit.

## Acceptance Criteria
- [x] `ns4 bench` hashes and `render_hash` equal `main`
- [x] Test: rest, drive change, notes, equal to the always-run stage

## Out of Scope
- Rate converters, fed stages

## Summary of Changes
A silent stage at a drive fixed point only moves the cabinet indices. Numbers in `docs/research/fx-idle-skip.md`.
