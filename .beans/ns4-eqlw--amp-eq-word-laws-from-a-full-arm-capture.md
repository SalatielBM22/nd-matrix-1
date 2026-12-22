---
# ns4-eqlw
title: 'Amp EQ word laws from a full ARM capture'
status: completed
type: task
priority: normal
created_at: 2026-12-22T18:00:00Z
updated_at: 2026-12-22T18:00:00Z
---

## Context
The joint mid gain by frequency words of the Amp EQ were ASSUMED (product form).

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Full capture run on the ARM harness (1,697 rows, not committed)
- [x] Laws ported opt-in; port words compared with the capture (`tools/fx_eq_law.py`)
- [x] Default render unchanged

## Out of Scope
Default flip. A law for the frequency words. The synth unit's words.

## Summary of Changes
- `fx/fw_eq_words.rs`, `--eq-word-laws`, `tools/fx_eq_law.py` and tests, `fx-eq-words.md` s9, D1179a.
