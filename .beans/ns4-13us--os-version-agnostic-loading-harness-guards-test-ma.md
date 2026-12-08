---
# ns4-13us
title: 'OS version agnostic loading: harness, guards, test matrix'
status: todo
type: task
priority: normal
created_at: 2026-12-08T13:00:01Z
updated_at: 2026-12-08T13:00:01Z
---

## Context
Audit PRs 2 to 6 of `docs/research/os-version-agnostic-loading.md` s5: `tools/arm_bulk_tables.py` crashes on v1.68, no common support error type (Farfisa guard says "v1.60 to v1.66"), no per-version real-file test matrix, Bass `A` ranges by per-version offset table (`OS_V168`), no boot traffic gate. Brief: `C:\tmp\audio-prompts\next\09-version-agnostic-rest.md`. Separate small PRs, in order.

## Higher Goal
Version agnostic loading with a clear failure message, testable by anyone holding the files.

## Acceptance Criteria
- [ ] 2: `arm_bulk_tables.py` on `arm_layout.bind`, Python test of equal final DSP state and boot order for v1.66 and v1.68
- [ ] 3: `FwSupport` error for Bass, Farfisa, Leslie, PNO image fnv guard, stale text removed
- [ ] 4: `NS4_OS_UPDATES` matrix, container fnv table, env dependent `render_opts` test fixed
- [ ] 5: Bass `A` ranges by content hash (new D number from main)
- [ ] 6: optional boot traffic gate, off by default

## Out of Scope
Probe scripts (item 7), class of `fx/fw_leslie_data_*` (owner call), no firmware bytes in git (D20, D128).
