---
# ns4-lla2
title: 'Keybed link and key/weight sender'
status: todo
type: task
priority: high
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A02 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The engine renders silence: after a NoteOn on UART2 PNO core 1 gets 42 housekeeping messages and no key flag or weight word (`docs/research/lle-engine-run.md`, Silence bisect 5), while the Python key path sends 126 (1 key) and 907 (8 keys) messages (`docs/research/org-system-run.md` s2). `Arm0` only models UART2 MIDI as input. The register values it serves are `ASSUMED`: 16550 `LSR` `0x60`/`0x61`, `IIR` `0x01`/`0x04` (`crates/nord-arm/src/machine/uart.rs:9,13`), CS2 "present" `0x80` (`panel.rs:11,16`), pressed key reads 0 (`tools/arm_keys.py:21,63`). The standalone PNO oracle uses a hand-made Vox weight map `note - 24`, weight 1 and level `DM(0x95B42)` 1.0 (`tools/pno_full_pass.py:34`, `docs/research/pno-full-pass.md:17,72,118`). Open since OQ19.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] The keybed consumer (ring consumer `0xC01CE7D8`, UART2 ISR `0x80000434` in OS v1.66), its packet format and the sender of the key flag and weight words are identified; addresses and formats (no firmware bytes) are written to `docs/research/`
- [ ] `Arm0` accepts key events through that path; a NoteOn gives the same DSP word set as the 126 and 907 message captures for 1 and 8 keys (unit tests on synthetic fixtures plus a documented command on the real image)
- [ ] The Vox weight map, weight and level words of `pno_full_pass.py` are replaced by what the ARM sends, or kept with the measured difference
- [ ] `uart.rs`, `panel.rs`, `arm_keys.py` status and polarity tags are changed with the TI UART table and the ISR's own reads as the check
- [ ] `lle_engine_run` with a NoteOn shows non-zero PNO core 1 output, or the next blocker is named in `lle-engine-run.md`
- [ ] Optional: logic analyzer capture of the keybed UART for packet timing and velocity encoding, or listed open
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
Audio equality with a hardware clip. Velocity curves. OLED and LED telemetry. Panel key map (`ns4-lle6`).
