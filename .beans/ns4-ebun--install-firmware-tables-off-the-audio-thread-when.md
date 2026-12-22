---
# ns4-ebun
title: Install firmware tables off the audio thread when options are applied
status: todo
type: task
created_at: 2026-12-22T15:10:07Z
updated_at: 2026-12-22T15:10:07Z
---

## Context
FirmwareOptions::apply_exact runs on the audio thread in the standalone app (AudioCommand::SetFirmwareOptions). Every switch that reads an NS4_WAVE_TABLES table there (WAVE bank, B3 wheel law, B3 key taper and others) reads the environment, allocates a path and locks a cache the first time it is applied. Raised by CodeRabbit on PR 1152.

## Higher Goal
No allocation or lock on the audio path.

## Acceptance Criteria
- [ ] Tables are prepared on the control thread and installed in the callback without allocating or locking
- [ ] A no-alloc test covers SetFirmwareOptions with an update file
- [ ] Re-applying the B3 key weights (both layers) is covered: no environment read, path allocation or cache lock, with a test

## Out of Scope
Per-sample rendering, which does not load tables. PR 1152 skips re-applying a loaded B3 wheel law and PR 1158 an installed key taper; both stay in scope until the no-alloc test covers them.

## Summary of Changes
-
