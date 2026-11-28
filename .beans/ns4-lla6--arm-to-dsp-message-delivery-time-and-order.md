---
# ns4-lla6
title: 'ARM to DSP message delivery time and order'
status: todo
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A06 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The engine applies a message before the target node's next pass, in ARM order, with no SPI frame, DMA or P4I latency; FX nodes see it up to two ticks later (`docs/specs/lle-engine.md` "Who owns time"). `docs/research/org-system-run.md` s5 lists the link as not modelled, `crates/nord-sharc/src/runner/msg.rs:7` maps word 2 to `base + word 1` by effect, and the ARM flow-control routine (`0xC006CA48` in OS v1.66) is stubbed to return 1. The link is microseconds against a 46.08 us pass, but it decides in which pass a gain or key word lands.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] ARM SPI clock and frame format are read from the firmware's SPI registers (the module clock depends on `ns4-lla1` / `ns4-lla5`) and the frame time is computed
- [ ] The DSP receive ISR length in SHARC cycles for a 3-word message is measured on the core model; the window from the last SPI word to the DM store is stated
- [ ] The flow-control condition is read from the disassembly and the number of calls in a program load that would block is counted
- [ ] The engine keeps "before the next pass" with the window documented, or gets a latency model (decision recorded)
- [ ] Optional: logic analyzer capture of one key-down message group against the DAC word clock
- [ ] `msg.rs:7` and the spec lines are retagged
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
Modelling SPI2 and the DSP DMA in the engine unless the numbers call for it.
