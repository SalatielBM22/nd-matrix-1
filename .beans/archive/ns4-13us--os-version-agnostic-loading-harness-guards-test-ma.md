---
# ns4-13us
title: 'OS version agnostic loading: harness, guards, test matrix'
status: completed
type: task
priority: normal
created_at: 2026-12-08T13:00:01Z
updated_at: 2026-12-17T13:32:00Z
---

## Context
Audit PRs 2 to 6 of `docs/research/os-version-agnostic-loading.md` s5: `tools/arm_bulk_tables.py` crashes on v1.68, no common support error type (Farfisa guard says "v1.60 to v1.66"), no per-version real-file test matrix, Bass `A` ranges by per-version offset table (`OS_V168`), no boot traffic gate. Brief: `C:\tmp\audio-prompts\next\09-version-agnostic-rest.md`. Separate small PRs, in order.

## Higher Goal
Version agnostic loading with a clear failure message, testable by anyone holding the files.

## Acceptance Criteria
- [x] 2: `arm_bulk_tables.py` on `arm_layout.bind`, Python test of equal final DSP state and boot order for v1.66 and v1.68
- [x] 3: `FwSupport` error for Bass, Farfisa, Leslie, PNO image fnv guard, stale text removed
- [x] 4: `NS4_OS_UPDATES` matrix, container fnv table, env dependent `render_opts` test fixed
- [x] 5: Bass `A` ranges by content hash (new D number from main)
- [x] 6: optional boot traffic gate, off by default

## Out of Scope
Probe scripts (item 7), class of `fx/fw_leslie_data_*` (owner call), no firmware bytes in git (D20, D128).

## Summary of Changes
- PR #906: `tools/arm_bulk_tables.py` on `arm_layout.bind` + v1.66 vs v1.68 boot parity test.
- PR #910: `FwSupport` error type and `check_pno_support` guard for Bass, Farfisa, Leslie.
- PR #912: `NS4_OS_UPDATES` real-file test matrix, `SUPPORTED_CONTAINERS`, and `render_opts` fix.
- PR #914: Bass `A` ranges resolved by content hash (`dm_image_text_by_hash`, D318).
- PR #915: optional `--verify-boot` / `NS4_BOOT_GATE=1` boot traffic gate.
