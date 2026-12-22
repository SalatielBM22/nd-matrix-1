---
# ns4-od38
title: Amp drive 127 is silent in the port (OQ38 a)
status: completed
type: bug
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context

OQ38 (a): the firmware amp drive port gave peak 0 at `kAmpDrive` 127.

## Higher Goal

The native core matches the firmware.

## Acceptance Criteria

- [x] Cause shown in the oracle
- [x] Fix with a test that failed first
- [x] Factory programs that use drive 127 counted (none)

## Out of Scope

OQ38 (b) and (c); EQ and delay feedback live compares.

## Summary of Changes

The stage seeds its smoothed phase where the chip's glide stops. `docs/research/fx-amp-drive-127.md`, D1105.
