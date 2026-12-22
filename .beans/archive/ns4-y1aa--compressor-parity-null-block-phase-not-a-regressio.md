---
# ns4-y1aa
title: 'Compressor parity null: block phase, not a regression'
status: completed
type: bug
priority: normal
created_at: 2026-12-20T17:49:24Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
Census PR 975 read the compressor null of the default chain against the firmware model at -48 dB (ns4-aj6l: was -88 dB).

## Higher Goal
Trust the FX parity nulls as a gate for the native core against the firmware.

## Acceptance Criteria
- [x] Reproduce and bisect: D187 (3cf5a98d5) compressor_row default
- [x] Cause: 4-frame block phase vs 2-frame upstream latency, native stage bit-exact (-329 dB)
- [x] Test fails before, passes after (parity limit -120 dB for the compressor)
- [x] Gates (fmt, clippy -D warnings, nord-tools tests, check_tests, check_fw_derived)
- [x] PR review

## Out of Scope
Any change to the default render, the LLE, fx_defaults_cmp.

## Summary of Changes
fx_parity::nulls aligns the model input phase; D342; docs/research/fx-compressor-null-block-phase.md.

Reconciled 2026-12-22 against origin/main: The compressor null came from the 4-frame block phase, not a regression (D342, docs/research/fx-compressor-null-block-phase.md). crates/nord-tools/src/fx_parity.rs aligns the model input and tests a -120 dB limit. PR #980 was reviewed and merged with green check runs.

Note: 'PR review' rests on a bot review plus the repo account's reply; no independent human approval is recorded.
