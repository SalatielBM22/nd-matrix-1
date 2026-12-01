---
# ns4-a701
title: 'A:52 exact LLE: find why the SMP chip output does not carry the note (OQ50)'
status: in-progress
type: task
created_at: 2026-11-29T06:03:56Z
updated_at: 2026-11-29T06:03:56Z
parent: ns4-lle1
blocked_by:
    - ns4-gqyu
---

## Context

With the library bound (ns4-gqyu, PR #746) a Clavinet note reaches voice start and the ARM sends 67 messages, all to the SMP chip (comm 4), none to PNO ([a52-library-bind](docs/research/a52-library-bind.md) s4). The exact render of A:52 is still digital silence; SMP output first differs from 0 at tick 4345, before the first note. The Python flow runs the key event, voice frame, voice start and level method twice, the Rust boot once.

## Higher Goal

A non-silent exact render of a piano program, so fast-versus-exact can be scored (Phase 8, ns4-lle1).

## Acceptance Criteria

- [x] Trace what the SMP chip does with the voice record at `0x92856` (reads, stream, output) after the note-on (`--trace-smp-voice`, s5; capped sample)
- [x] Bind a second entry (`select(core, id, 1)`) and say whether the second key event / voice frame / voice start appear (no: counts stay at 1, `[core+8]` stays 0; a52-library-bind s6)
- [ ] Re-run with the timer latency constants of PR #752 (START 1, STOP 2) and say whether SMP output changes (not reproduced)
- [x] Say whether the assumed DSP-ready hooks (`GpioReady`, `StatusReady`) change the SMP result (without them no descriptor is placed; with them the silence is unchanged; a52-library-bind s6)
- [x] Result recorded in `docs/research/a52-library-bind.md`, OQ50 updated (stays open)

## Out of Scope

- The firmware's own trigger of select (ns4 bean for OQ49).
- A model of the unit's storage.

## Summary of Changes

Added `--trace-smp-voice`, `--library-second`, `--no-dsp-ready` and `arm_sound_probe --second-npno`, with tests. Re-measured the SMP trace with and without the note: the note populates the descriptor and drives 2,688 sample-word reads, the 27 polling reads are not note-attributed, host output stays zero. Three earlier claims are ASSUMED until reproduced. Diagnosis PR: four-config re-measure, the gate-word write alone gives the first note (a52-library-bind s6); the PR #752 constants are still not reproduced. OQ50 stays open, so this bean stays in progress.
