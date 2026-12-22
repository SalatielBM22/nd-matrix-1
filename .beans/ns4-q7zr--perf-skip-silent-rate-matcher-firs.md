---
# ns4-q7zr
title: 'Perf: skip rate matcher FIRs over silent rings (#691, #654)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Follow-up of `ns4-f7sk`: silent chains still convolve all zero rings.

## Higher Goal
Cheaper silent chains without changing any output bit.

## Acceptance Criteria
- [x] `ns4 bench` hashes and `render_hash` equal `main`
- [x] Test: skipped and convolving matcher give the same bits

## Out of Scope
- `canon_rate`

## Summary of Changes
`RateMatch` tracks how long each ring stays non-zero. Numbers in `docs/research/fx-idle-skip.md`.
