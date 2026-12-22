---
# ns4-aj6l
title: Compressor default null against the firmware port fell from -88 to -48 dB
status: completed
type: task
priority: normal
created_at: 2026-12-20T13:35:08Z
updated_at: 2026-12-22T19:06:38Z
parent: ns4-tg1t
---

**Context**: tools: fx_parity_null (this census, 2026-12-20, base 03826a60f): the default chain (FirmwareFx::PARITY) against the firmware single-port model for the compressor gives null -326.0 dB at amount 32 but -48.8 and -47.7 dB at amounts 64 and 127 (slow) and -48.8 dB at 64 fast. program-ranking-fx s3.3 recorded -89.7 to -85.6 dB for the same cases on 2026-11-18, so something that landed since (D214 compressor ordering, D173, D325) cost about 40 dB of null depth. Every other ported family is at -314 dB or better.

**Higher Goal**: The default compressor reproduces the firmware compressor port to the depth it did when it was verified.

**Acceptance Criteria**
- [x] Bisect the change that moved the null from about -88 to -48 dB (git log on fx/compressor and the chain order) and say whether it is a regression or an intended change.
- [x] If a regression, a test in nord_tools::fx_parity pins the depth (fails first) and the fix restores it; if intended, record why in fx-compressor-row and the parity test bound.

**Out of Scope**: Changing compressor behaviour beyond restoring the port.

**Summary of Changes**: (fill when completed)

## Summary of Changes
Reconciled 2026-12-22 against origin/main: The drop to -48 dB was bisected to the D187 compressor row and is a block-phase artefact of the harness, not a regression (docs/research/fx-compressor-null-block-phase.md). fx_parity now aligns the block phase and its test asserts -120 dB for the compressor (D342).

Note: The reason is recorded in the block-phase note and D342 rather than in fx-compressor-row.md.
