---
# ns4-fxas
title: 'Effect ASSUMED tags against the firmware'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context

`crates/nord-core/src/fx` still carried `ASSUMED` tags that later firmware work may answer.

## Higher Goal

The native core matches the firmware (ROADMAP, provenance).

## Acceptance Criteria

- [x] Each constant listed in `fx-assumed-audit.md` has a verdict (Leslie, cabinet, master comp / EQ left out)
- [x] Firmware answered audible values are opt-in, default unchanged and tested
- [x] Stale comments corrected

## Out of Scope

Deleting the duplicated fallback models (separate change), default flips, new captures.

## Summary of Changes

`--fx-delay-swing` (D1084), comment fixes, `docs/research/fx-assumed-audit.md`.
