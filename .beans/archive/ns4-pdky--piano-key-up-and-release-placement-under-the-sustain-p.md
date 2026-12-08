---
# ns4-pdky
title: 'Piano: key-up and release placement under the sustain pedal (OQ20 residual)'
status: completed
type: task
priority: normal
created_at: 2026-11-28T15:00:00Z
updated_at: 2026-11-28T16:00:00Z
---

## Context
D262 (accepted, merged #724) made notes struck under the damper pedal take the firmware voice list. The firmware key-up record placement under the pedal (stroke kind 2) was left unmodelled (OQ20): the engine holds pedal-held voices and releases them at the lift with its own rule.

## Higher Goal
The release of a note struck or held under the sustain pedal matches the firmware: key-up record placed at the same moment, with the same velocity, gain and decay as the real ARM + SMP path.

## Acceptance Criteria
- [x] Firmware behaviour for cases (a) to (d) recorded with a reproducible command and derived numbers (`tools/arm_piano_keyup.py`, `docs/research/piano-pedal-keyup.md`)
- [x] Engine matches where the firmware is observable: plain and lift-first key-up, hold under the pedal already match (no change); re-strike under the pedal opt-in `--firmware-piano-pedal-restrike` with unit tests (D263)
- [x] Spec, decision entry, OQ20 and ROADMAP updated; all AGENTS.md checks pass; draft PR opened, not merged
- [x] Pedal-lift key-up and release (cases (a), (b)) observed on the firmware (2026-12-05, `--skip-spin`, [piano-pedal-keyup](../docs/research/piano-pedal-keyup.md) s3b; the block was the 48-unit key-up wait inside the timer interrupt pump). Superseded text: 2026-12-05: the block is not an SMP allocation reply and not a time-out (the MIDI consumer is never scheduled again after a completed key-up, ring tail fixed for 20,000 idle ticks; a lift runs stage 1 only, also for sostenuto); the waiting task is unidentified. Next: find it, then decode `0xC00AD4DC` stage 2 and the timer job `0xC003EDE8` ([pedals-firmware](../docs/research/pedals-firmware.md) s6)
- [x] Half pedal law on the MIDI path: CC64 acts only on 0 / 64 (half) / 127 (full), every other value is ignored from up and from down ([pedals-firmware](../docs/research/pedals-firmware.md) s3; corrects "65 to 126 up"). The pedal jack path is not observable in the harness (open, OQ52)

## Progress 2026-12-05
Sostenuto (CC66) and soft pedal (CC67) observed on the ARM + SMP path and compared with the engine (sostenuto matches; soft pedal differs in size and decay word, reported, not changed). New `tools/arm_pedal_probe.py`.

## Progress 2026-12-05 (D279)
The CC64 law (0 / 64 / 127 only, 64 = half) and the soft pedal law (velocity - 15 plus the residual) are the native engine defaults, owner approved via the orchestrating session; opt-outs `--legacy-pedal-cc64`, `--legacy-piano-soft-pedal`; tests in `engine/tests_pedals.rs` and `piano/soft_pedal.rs`.

## Progress 2026-12-05 (D282)
Cause of the harness block found and fixed in `tools/arm_piano_keyup.py --skip-spin`; (a), (b), re-strike, half pedal and second note observed; the re-strike hold is the default (owner OK relayed by the orchestrating session), `--legacy-piano-pedal-restrike` opts out.

## Out of Scope
Slew, chain scale and other piano flags; the Velvet clip spectral gap; anything outside pedal-related key-up placement.

## Summary of Changes
New `tools/arm_piano_keyup.py` (+ test), `piano/pedal_restrike.rs` (opt-in), research note, D263, spec, OQ20, ROADMAP, audit row.
