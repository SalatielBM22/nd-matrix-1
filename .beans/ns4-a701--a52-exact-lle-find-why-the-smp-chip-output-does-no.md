---
# ns4-a701
title: 'A:52 exact LLE: find why the SMP chip output does not carry the note (OQ50)'
status: todo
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

- [ ] Trace what the SMP chip does with the voice record at `0x92856` (reads, stream, output) after the note-on
- [ ] Bind a second entry on layer 1 (`select(core, id, 1)`) and say whether the second key event / voice frame / voice start appear
- [ ] Re-run with the timer latency constants of PR #752 (START 1, STOP 2) and say whether SMP output changes
- [ ] Say whether the assumed DSP-ready hooks (`GpioReady`, `StatusReady`) change the SMP result
- [ ] Result recorded in `docs/research/a52-library-bind.md`, OQ50 updated or closed

## Out of Scope

- The firmware's own trigger of select (ns4 bean for OQ49).
- A model of the unit's storage.

## Summary of Changes

(fill in when done)
