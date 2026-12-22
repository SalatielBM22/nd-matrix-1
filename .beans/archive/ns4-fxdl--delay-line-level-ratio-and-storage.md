---
# ns4-fxdl
title: 'Delay line: firmware level ratio and 16-bit storage (opt-in)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T15:00:00Z
updated_at: 2026-12-22T15:00:00Z
---

## Context
The engine delay ran the firmware matrix, all-passes and time law, but not what the routine does to the samples it writes into its line.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] The unit's words captured; inert ones identified
- [x] Level ratio and packed storage match the routine port
- [x] Opt-in; default unchanged (`render_hash`)

## Out of Scope
Default flip. Feedback effects (stage routing not decoded).

## Summary of Changes
- `fx/fw_delay_line.rs`, `FirmwareFx::delay_line`, `docs/research/fx-delay-line.md`.
