---
# ns4-v8sd
title: 'Perf research: block processing and runtime SIMD (#691)'
status: completed
type: task
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691 proposes block processing plus `fearless_simd`.

## Higher Goal
Decide with measurements.

## Acceptance Criteria
- [x] Measured prototype, bit identical to the current kernel
- [x] Decision recorded as proposed (D501)

## Out of Scope
- Changing product code or adding dependencies

## Summary of Changes
`docs/research/simd-eval-691.md`, D501.
