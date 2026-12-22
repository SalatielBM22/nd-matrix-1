---
# ns4-gqyu
title: Serve a piano library to the Rust ARM and bind it (OQ49)
status: completed
type: task
priority: normal
created_at: 2026-11-29T05:03:54Z
updated_at: 2026-12-22T19:06:38Z
parent: ns4-lle1
blocked_by:
    - ns4-urg9
---

## Context

[a52-end-to-end](docs/research/a52-end-to-end.md) found that the exact LLE has no sound library: the Rust boot has no storage model, the 120 sound pool objects stay unloaded and `[core+4]` is 0, so a note never reaches the key path. ns4-urg9 left the native library stub out of scope. PR #746 adds it.

## Higher Goal

Render a piano program through the exact LLE and compare it with the fast engine (Phase 8, ns4-lle1).

## Acceptance Criteria

- [x] `machine/library.rs`: native `LibraryStub` over the file read `0xC0094EA0` and directory lookup `0xC0096264`, with a call log of arguments and return values
- [x] `nord_lle::sound_bind::bind_library`: serves a `.npno` read at run time (D20), calls load op 1 and select, reports `[core+4]`
- [x] `lle_engine_run --library`, `arm_sound_probe --npno`
- [x] Tests: synthetic-machine `bind_library`, `BootOpts::prepare`, `run_hook` with the library hooks (mutants of hook order and `set_library` fail)
- [x] A:52 measured: sound binds, note reaches voice start ([a52-library-bind](docs/research/a52-library-bind.md))
- [x] Note-on path traced against the Python flow: the note goes to the SMP chip only (PNO key words are an organ-engine matter); the SMP silence moves to ns4-a701 (OQ50)
- [x] Firmware trigger of select: not found, moved to ns4-c3lg (OQ49)

## Out of Scope

- A model of the unit's storage and filesystem.
- Fast-versus-exact error numbers (ns4-z0mb, ns4-o9kr).
- Why SMP output stays silent (ns4-a701) and what triggers select (ns4-c3lg).

## Summary of Changes

PR #746: `library.rs`, `sound_bind.rs`, hooks (`Count`, `LibraryRead`, `LibraryLookup`, `GpioReady`, `StatusReady`), CLI flags, note `a52-library-bind.md`.

Reconciled 2026-12-22 against origin/main: A native LibraryStub (crates/nord-arm/src/machine/library.rs) and nord_lle::sound_bind::bind_library serve a user .npno to the Rust ARM, with tests in sound_bind.rs and machine/hooks.rs. lle_engine_run --library and arm_sound_probe --npno expose it. The A:52 result is in docs/research/a52-library-bind.md; the SMP silence and select trigger moved to ns4-a701 and ns4-c3lg.
