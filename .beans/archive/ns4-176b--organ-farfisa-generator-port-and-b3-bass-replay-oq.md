---
# ns4-176b
title: 'Organ: Farfisa generator port and B3 Bass replay (OQ18)'
status: completed
type: task
priority: normal
created_at: 2026-11-13T18:01:05Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
OQ18: the Farfisa (generator `0x122A71`, processor `0x122B85`) and B3 Bass (`0x122296`) PNO core 1 paths were never replayed in the oracle; the two event-2 chain objects and the `Edt_Org_kModel` value order were open.

## Higher Goal
Locate and port every organ tone source of the firmware (TD-04) with oracle evidence.

## Acceptance Criteria
- [x] Complete passes of models 2 and 5 with the ARM's own messages and a chord (`tools/organ_fb_pass.py`, `sharc-pass`)
- [x] Farfisa generator decoded; bit-exact Python model with oracle verification (`organ_farfisa_ref.py`, `organ_farfisa_oracle.py verify`)
- [x] Opt-in `ToneWheelSource::FarfisaWheels`, ring within 4.0e-5 / 104.5 dB of the oracle, default `render_hash` unchanged
- [x] Research note, spec 3.1.8, OQ18, TD-04, ROADMAP updated
- [x] Farfisa processor and B3 Bass processor bit-exact models and ports (blocked: ARM weights and filter tables never captured, OQ19)

## Out of Scope
The Farfisa and Bass processors, the Farfisa vibrato mapping, the scanner stage.

## Summary of Changes
See PR (`feat/organ-farfisa-bass`).

Reconciled 2026-12-22 against origin/main: The Farfisa generator is ported and both processors now run bit exact against the oracle as opt-in stages (D71, D74), with native Rust equations bit identical to the interpreter (D296, D299). Goldens and tests are in `organ/farfisa_fw` and `organ/b3_bass_fw`; the firmware-backed ones need the local update file. Defaults are unchanged.

Note: The 'blocked: weights never captured' text is obsolete. OQ18 row in docs/OPEN-QUESTIONS.md still asks for these bit-exact models (stale). Real-time budget for the stages remains in TD-15; no hardware clip.
