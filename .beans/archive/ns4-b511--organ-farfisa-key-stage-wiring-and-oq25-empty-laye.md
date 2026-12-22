---
# ns4-b511
title: 'Organ: Farfisa key stage wiring and OQ25 empty layer enables'
status: completed
type: task
priority: normal
created_at: 2026-11-14T11:48:57Z
updated_at: 2026-12-22T19:06:36Z
---

## Context
PR 147 left the Farfisa processor unwired, the B3 Bass table unported and 9 factory programs silent under --firmware-routing (OQ25).

## Higher Goal
1:1 audio parity of the organ models and firmware layer routing.

## Acceptance Criteria
- [x] OQ25 analysed with the ARM program routing tool and the section table decode; rule implemented opt-in
- [x] Farfisa key stage (key-down weights x measured line gain) wired behind --farfisa-processor
- [x] B3 Bass table and wiring (not ported, documented)
- [x] Unit tests, docs and ROADMAP in sync

## Out of Scope
Bit-exact 0x122B85 / 0x122296 models (B3 Bass: see ns4-4wzo).

## Summary of Changes
See docs/research/engine-routing.md s7 and docs/research/organ-farfisa-bass.md s9.

Reconciled 2026-12-22 against origin/main: OQ25 routing is analysed and opt-in, and the Farfisa key stage is wired behind --farfisa-processor (render_opts.rs, docs/research/engine-routing.md s7, organ-farfisa-bass.md s9). The B3 Bass tables and stage are now ported and wired opt-in (organ/b3_bass_keys.rs, organ/b3_bass_stage.rs, --b3-bass-processor, D041, D071, D466). A known fidelity gap of those tables stays open as OQ90.

Note: OQ90: the ported Bass tables drive items that a real B3 Bass note-on does not call (docs/specs/organ-engine.md 'Known gap'); keep that visible after closing.
