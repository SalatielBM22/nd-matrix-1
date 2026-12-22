---
# ns4-k4wt
title: 'Perf: compile-time organ footage weights (#691)'
status: completed
type: task
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691: audio CPU load. `key_footage_weights` was about 5 % self time of `ns4 bench --scenario worst`.

## Higher Goal
Cheaper blocks with bit-identical output.

## Acceptance Criteria
- [x] Hashes of `ns4 bench --scenario worst|typical|idle|organ-bass|organ-farfisa` equal a build of `main`
- [x] Test compares the table with the run-time rule bit for bit

## Out of Scope
- The rest of the B3 weight path

## Summary of Changes
128-entry compile-time table. Numbers in `docs/research/organ-key-table-691.md`.

Follow-up: the table carries its provenance tag (review nit on #1053).
