---
# ns4-ftz1
title: 'Release tail denormal stall in the standalone (#691)'
status: completed
type: bug
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691: the standalone misses every deadline. The worst case costs 16 to 18 ms per 128-frame block after a release, against 2.667 ms.

## Higher Goal
The standalone plays without dropouts after keys are released.

## Acceptance Criteria
- [x] The tail is reproducible with `ns4 bench --scenario release`
- [x] The standalone callback flushes denormals and restores the thread's mode
- [x] `worst`, `typical`, `idle` and `--gui` bench hashes unchanged
- [x] Decision, research note and spec updated

## Out of Scope
- Offline render float mode, plugin reset cost, editor repaint cost

## Summary of Changes
- `FlushDenormals` guard in `nord-core`, held by the standalone callback and the benches (D441).
- `release` bench scenario: 16.86 ms to 0.83 ms per block, same hash.
