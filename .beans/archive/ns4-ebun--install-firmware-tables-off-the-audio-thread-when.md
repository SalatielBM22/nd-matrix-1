---
# ns4-ebun
title: Install firmware tables off the audio thread when options are applied
status: completed
type: task
created_at: 2026-12-22T15:10:07Z
updated_at: 2026-12-23T00:00:00Z
---

## Context
FirmwareOptions::apply_exact runs on the audio thread in the standalone app (AudioCommand::SetFirmwareOptions). Every switch that reads an NS4_WAVE_TABLES table there (WAVE bank, B3 wheel law, B3 key taper and others) reads the environment, allocates a path and locks a cache the first time it is applied. Raised by CodeRabbit on PR 1152.

## Higher Goal
No allocation or lock on the audio path.

## Acceptance Criteria
- [x] Tables are prepared on the control thread and installed in the callback without allocating or locking (PR #1200, D1200: `reserve_audio_stages` builds them; the standalone app and the plugin call it)
- [x] A no-alloc test covers SetFirmwareOptions with an update file (`crates/nord-core/tests/no_alloc_organ_parts.rs`; PR #1200 ran it with the v1.66 update file: 0 allocator calls; CI has no update file and covers the no-file case only)
- [x] Re-applying the B3 key weights (both layers) is covered: no environment read, path allocation or cache lock, with a test (`every_organ_option` has `b3_key_weights` and is applied twice; `organ/firmware_parts.rs` test `a_reserved_layer_loads_nothing_later`)

## Out of Scope
Per-sample rendering, which does not load tables. PR 1152 skips re-applying a loaded B3 wheel law and PR 1158 an installed key taper; both stay in scope until the no-alloc test covers them.

## Summary of Changes
2026-12-23: closed on evidence. PR #1200 (D1200) prepares the organ firmware tables and the WAVE bank at set-up; applying options in the callback no longer reads the environment, allocates or locks. Only `NS4_WAVE_TABLES` at option parse (off the audio thread) reads the update file.
