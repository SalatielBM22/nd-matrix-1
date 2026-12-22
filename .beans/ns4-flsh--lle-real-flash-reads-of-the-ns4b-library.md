---
# ns4-flsh
title: LLE real flash reads of the .ns4b library
status: completed
type: task
priority: normal
created_at: 2026-12-21T01:00:00Z
updated_at: 2026-12-21T04:00:00Z
---

## Context

The LLE served zeros for the ARM's flash and FAT sector reads, so the sample manager, sample maps and piano stroke tables were empty (ROADMAP "real flash reads", OQ22, D176, D196).

## Higher Goal

Make the native core match the firmware with the LLE as oracle; find the writer of the SY pitch entry `e`.

## Acceptance Criteria

- [x] Opt-in read-only backend `NS4_LLE_FLASH_IMAGE=<.ns4b>`, default off, digests unchanged, no library bytes in the repo
- [x] Unit tests on synthetic archives; local-data test returns early without the files
- [x] Boot and Sample program run with the real bank, numbers in `docs/research/lle-flash-reads.md`
- [x] OQ22, ROADMAP and decision D371 updated
- [x] Note-on fault at tick 557 explained (D425, lle-flash-reads 3b)

## Out of Scope

Real-time use; placing the 10 pianos and 92 samples that do not fit the block tables; changing any default.

## Summary of Changes

`FlashBacking` in nord-arm, `library_flash.rs` in nord-lle, wiring in the golden world and `lle_engine_run`, probe test `library_flash_boot.rs`, research note, D371.

Measurements are a single-run measurement on 2026-12-21, tree `04ec4c2`; repeating it needs the factory bank and OS v1.66 files that CI and reviewers do not have (commands in `docs/research/lle-flash-reads.md` section 2).

## Summary of Changes (note-on follow-up, 2026-12-21)

- Cause of the tick 557 fault: frozen tick word in injected IRQs plus an abandoned handler (D425); `irq_tick_step = 1` completes a note-on (23 ARM to SY stores, none to `e` or the step word, D427).
- Opt-in `lle_engine_run` options and `Hook::CaptureRegs`, `Arm0::boot_with_budget` (D426).
- SY side blocked by the SY ISR hang in the flash service loop (D428); writer of `e` stays open, `with_pitch_entry` stays a model.
- #1007 hygiene: I/O errors surfaced, `checked_add`, tests split (D429).
