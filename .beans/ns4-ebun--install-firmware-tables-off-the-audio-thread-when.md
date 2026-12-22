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

## Out of Scope
Per-sample rendering, which does not load tables. Re-applying already loaded tables is skipped since PR 1152 and 1158.

## Summary of Changes
-
