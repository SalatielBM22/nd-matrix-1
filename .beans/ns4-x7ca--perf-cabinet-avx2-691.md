---
# ns4-x7ca
title: 'Perf: AVX2 cabinet kernel chosen at runtime (#691)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691; SIMD asked for after D501.

## Higher Goal
Cheaper blocks with unchanged output.

## Acceptance Criteria
- [x] Hashes equal `main`; the two builds compared bit for bit
- [x] Measured

## Out of Scope
- Other kernels, a SIMD library

## Summary of Changes
`fx/fw_cabinet_simd.rs`. Numbers in `docs/research/cabinet-avx2-691.md`.
