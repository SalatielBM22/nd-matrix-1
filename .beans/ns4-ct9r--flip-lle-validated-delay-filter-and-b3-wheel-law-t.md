---
# ns4-ct9r
title: Flip LLE-validated delay filter and B3 wheel law to default
status: completed
type: task
created_at: 2026-12-22T08:43:25Z
updated_at: 2026-12-22T08:43:25Z
---

## Context
Owner asked (2026-12-22) to flip to the core default everything validated against the LLE, with D22 guard numbers shown before merge. Candidates of PR 1126 ([optin-batch-measurement](../docs/research/optin-batch-measurement.md)): delay feedback filter, delay ping-pong, CHOR on 40-bit registers, B3 wheel law, percussion gain and percussion envelope.

## Higher Goal
The default render follows the firmware wherever that does not make the comparison with the hardware worse.

## Acceptance Criteria
- [x] D22 guard per switch: 17-clip mean, organ clips for the B3 switches, 384-program sweep, CHOR CPU
- [x] Only the passing switches are flipped, each with an opt-out flag
- [x] Unit tests that fail without the change
- [x] Specs, ROADMAP and a decision record updated

## Out of Scope
Piano chain / slew and anything rejected by ear; the plugin's defaults for switches that need the OS update file; merging before the owner has seen the numbers.

## Summary of Changes
- `FirmwareFx::delay_fb_filter` is on in `ALL` / `PARITY`; `--legacy-delay-fb-filter` opts out.
- The B3 wheel law is on wherever `NS4_WAVE_TABLES` names a readable OS update file; `--b3-wheel-law off` and `--legacy-all` opt out.
- Ping-pong, CHOR 40-bit and both percussion switches stay opt-in.
