---
# ns4-lla9
title: 'DSP side handshakes and start-up words'
status: todo
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A10, A11, A16, A17 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

Four small DSP-side assumptions: (A10) FX Core2's wait for Core1's pass counter is played by `FxPeer` (0 at pass 0, then 1..7 cycling) with one fixed ping buffer (`runner/fx_run.rs:7,26,149-175`) although both FX cores run for real in the engine; (A11) `DM(0x3E021)` returns the ranges opened since its last read and transfers complete at once (`core/periph/epdma.rs:26`, `docs/research/org-system-run.md:16,101`; it moves ORG core 2 passes 15 to 20 only); (A16) the external delay window is plain 1 MiB memory with no latency (`core/sdram.rs:13,15`); (A17) boot device words `DM(0x3108D008)` = 5, `0x3108C06C` = `0x400`, `0x3108C00C` = 4, `0x282C0380` = 1 and others, and boot lengths, are set by the presets (`runner/live_presets.rs:40-43,67,96,108`, `fx_run.rs:51-80`); any `0x3xxxxxxx` register outside the modelled blocks reads back what was stored (`core/memory.rs:37`). ORG core 1 never returns to its poll loop under the `org` preset and is not loaded.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] FX Core2's wait reads Core1's real `DM(0xB0141)`; the sequence is compared with `FxPeer::counter`; the writers of both ping selectors are traced
- [ ] The loop body at `0x12717C..0x12717F` is disassembled; ORG core 2 passes 15 to 20 run with counts 0, 1, 2 and the SRAM diff is recorded
- [ ] An `AccessLog` census of external addresses over a program sweep bounds the delay window; `sdram.rs` tags follow
- [x] Each boot wait loop's register bits are named against the CCES headers; presets are derived from them or retagged; the reason ORG core 1 does not idle is found (`docs/research/dsp-boot-gate-registers.md`; the `0x28xxxxxx` gate words are peer-core L1 aliases, writer not yet traced)
- [ ] A per-preset list of DSP register accesses outside the modelled blocks exists (`memory.rs:37`)
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
SEC, SPI2 and DSP DMA models. Loading ORG core 1 into the engine unless the cause is trivial.
