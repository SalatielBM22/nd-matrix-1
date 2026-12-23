---
# ns4-lla4
title: 'Chip to chip topology, hop latency, mixing and pass start'
status: todo
type: task
priority: high
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Audit rows A04, A09 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The whole audio topology is a default: `pno1 pno2 org2 sy smp` into `fx1` at gain 1.0, `fx1` into `fx2`, `fx2` to the host (`crates/nord-lle/src/load.rs:127-145`, `runner/lle_system.rs:15`, `runner/audio_bus.rs:7`, `docs/research/sharc-audio-bus.md:30-34`). Partly supported by D39 (SMP ring received by the FX image on SPORT3B, PNO 2D blocks summed unscaled). Unknown: which tone lane enters which SPORT, Core1 to Core2, which core feeds the DAC, the DMA double-buffer depth (one tick per hop is assumed), the phase of FX against tone passes, and what the audio DMA writes into the pass-input words `DM(0xB0078)` (20 words) and `DM(0xB00C8)` (12 words) (`runner/system.rs:9,20`; the stub re-stores their value). A pass starts by a host-side mailbox write or P4I status 1; `--sec-id 94` gives identical pass hashes but its source is "ASSUMED to be the right one" (`core/periph/sec.rs:9`, `mod.rs:44`).

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] Table of every SPORT and DAI pin routing of the 7 DSP cores from the loader data: direction, buffer address, length, owner core (`0x310C90C0..0x310C9314`, PORTA..D `0x31004000..`, SPORT DMA descriptor lists), in `docs/research/`
- [ ] Tone chip to FX input mapping, Core1 to Core2, the core that feeds the DAC and the gains are derived; `default_routes` follows from them or the difference is explained
- [ ] The DMA-filled pass-input words are traced to their source buffers; the refresh stub is replaced or its error bounded
- [ ] Hop latency and the phase of tone against FX passes follow from descriptor depth and the SEC source that starts each pass
- [ ] Board wiring is checked against a schematic or photos where available, otherwise listed in `docs/OPEN-QUESTIONS.md`
- [ ] Tags at `load.rs:127`, `lle_system.rs:15`, `audio_bus.rs:7`, `audio_bus_node.rs:8`, `system.rs:9,20`, `periph/mod.rs:44`, `sec.rs:9` follow the result
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
Moving the bus to real time or to the threaded scheduler. HLE routing. Analog stage (`ns4-lla8`).

## 2026-12-23
Partial evidence, no box ticked: D482 ([lle-fx-routing](../docs/research/lle-fx-routing.md) s1, s2) reads the strip and DAC descriptors from the L2 images (DAC ring on FX core 1 VERIFIED; PNO mapping EMPIRICAL, ORG order ASSUMED), explains why the `fx1 -> fx2` default route is wrong, and applies it opt-in (`--fx-routing firmware`). Still missing: the full SPORT and DAI table of all 7 cores, the gains, hop latency and pass phase.
