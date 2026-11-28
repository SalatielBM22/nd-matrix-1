---
# ns4-lla7
title: 'SY1SY2 sample feed'
status: todo
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A07 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

SY1SY2 runs on a placeholder: one FIFO reset per batch of ARM messages, staging buffers refilled with a header word the unpacker accepts so the ring carries control flow and no sample data (`crates/nord-sharc/src/runner/live_sy.rs:12,13,47`, D111), two audio ISRs per bus tick (`runner/audio_bus_sy.rs:8`), external-port DMA complete at once with no bus timing (`core/periph/epchain.rs:19,169`). In the engine run SY is loaded and idle (no message for comm 3), so the synth and sample layers that use it produce nothing real.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] The external-port chain of the SY image (204 TCBs, VERIFIED) is modelled against the user's sample bank, as `smp_refill` does for `.npno`; no placeholder `STAGING_FILL` remains in the LLE path
- [ ] SY frame words for a sample program equal the HLE sample engine within the verified resampler bound (test on a synthetic fixture, command on real data)
- [ ] The ISR rate per tick is retagged EMPIRICAL with D211 as the source
- [ ] An EMPIRICAL comparison with a hardware recording of a sample program is made, or listed in `docs/OPEN-QUESTIONS.md`
- [ ] `live_sy.rs`, `audio_bus_sy.rs`, `epchain.rs` tags follow the result
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
The SMP piano path (done in `ns4-pnoc`). Shipping sample data.
