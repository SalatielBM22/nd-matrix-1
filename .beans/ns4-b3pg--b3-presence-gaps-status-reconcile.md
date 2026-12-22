---
# ns4-b3pg
title: "B3 presence gaps: reconcile ring DMA and processor 0x121E2B status"
status: completed
type: task
priority: normal
created_at: 2026-12-21T01:00:00Z
updated_at: 2026-12-21T01:30:00Z
---

## Context
ROADMAP (2026-11-15) and audio-remaining row 9 name the Leslie ring DMA and the B3 processor `0x121E2B` as the two gaps behind the B3 presence residual (mid +3, brilliance +5 dB). D286, D288, D304, D306 closed both as models.

## Higher Goal
Native core matches the firmware; the LLE is the oracle.

## Acceptance Criteria
- [x] Processor bit exactness re-run on OS v1.68 (`b3_bass_fw`, 76 unit tests passed)
- [x] Ring DMA reading decided: FIR0 (D304), D126 `RingDma` marked superseded
- [x] ROADMAP, OPEN-QUESTIONS, audio-remaining, decision D360 in sync
- [ ] Clip residual re-measure and a denser processor input set (needs local data, commands in the note)

## Out of Scope
Default audio changes, a native send-gain model, new firmware-derived data (D20, D128).

## Summary of Changes
New note `docs/research/b3-presence-gaps-status.md`, D360, ROADMAP / OQ42 / row 9 updates, `ringdma.rs` doc comment. No audio behaviour changed.
