---
# ns4-f7sk
title: 'Perf: skip silent FX chains bit exactly (#691, #654)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Every layer FX chain runs each frame, also for layers that never sounded. The worst `ns4 bench` scenario misses the 2.667 ms deadline.

## Higher Goal
Fewer deadline misses without changing any output bit.

## Acceptance Criteria
- [x] `ns4 bench` hashes of every scenario and `render_hash` equal `main`
- [x] Test: chain skipped, note, decayed tail, note again, equal to the always-run chain
- [x] Gain per scenario measured (mean and p99)
- [x] No allocation or lock on the audio path

## Out of Scope
- Amp stage and rate converter shortcuts (follow-up PRs)
- Block processing, SIMD, multi-core chains

## Summary of Changes
Never-fed multi-tap reverbs count silent calls and apply them in closed form (D1098). Fed chains never reach exact zero, so scenarios with all chains fed gain nothing. Numbers in `docs/research/fx-idle-skip.md`.
