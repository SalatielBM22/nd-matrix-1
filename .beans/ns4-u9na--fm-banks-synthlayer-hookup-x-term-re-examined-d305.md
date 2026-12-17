---
# ns4-u9na
title: 'FM banks: SynthLayer hookup, x term re-examined (D305)'
status: completed
type: task
created_at: 2026-12-07T02:20:39Z
updated_at: 2026-12-07T02:20:39Z
---

## Context

audio-remaining row 10 (FM banks 1 and 2). D92/D96/D107 decoded the FM stages (`synth/fw_fm/`; the
Python models are bit exact against the ARM/SHARC oracle, the Rust port matches them within
tolerance, measured 6e-7, not bit for bit) and wired `FmVoice`'s pitch, P and ARM words, but left
three things open:
the output level (no FM clip exists), the depth source `x` (`DM(I2-5)`, tagged ASSUMED "image
constant 0.2"), and the hookup into `SynthLayer` (nothing on the default or opt-in render path
ever called `FmVoice`).

## Higher Goal

Close as much of row 10 as the available evidence supports, without inventing unverified
behaviour: make the voice actually reachable from a `SynthLayer` (opt-in), and either confirm or
correct the `x` assumption with real evidence (LLE reads, the committed P-word sweep), reporting
negative findings where the level question cannot be closed in this PR.

## Acceptance Criteria

- [x] `FmVoice` (via a new layer-constant `FmProgram` plus a per-voice `FmVoiceStream` resampler)
      is reachable from `SynthLayer::render_frame` behind a new opt-in flag `--synth-fw-fm`
      (`SynthLayer::fw_fm_voice`), default off; `render_hash` and every default render unchanged.
- [x] The per-voice addition stays inside the stack-footprint budgets of
      `engine/tests_footprint.rs` (table lives once per layer, not per voice, TD-05).
- [x] `x` (`DM(I2-5)`) is re-examined with real evidence (the committed P-word sweep shows the FM
      apply never writes it; two independent LLE fresh-boot reads of `DM(0xC1695)` both show `0`,
      not `0.2`); the engine's behaviour is only changed if the new evidence actually supports a
      different, non-regressing default (it does not here, see Decision 3 of D305), so `X_DEFAULT`
      stays `0.2`, now documented honestly as unverified rather than a measured constant.
- [x] Attempted the LLE-based level comparison (`tools/compare_core_lle.py` convention) with a
      from-scratch synthetic FM-only program; reported the negative result (stayed silent without
      the FX-install protocol other audio-remaining rows needed) rather than claiming a number.
- [x] Unit tests for `FmProgram`, `FmVoiceStream` (including the native-rate exactness test and a
      no-alloc test), the `synth_params.rs` wiring, the `render_opts.rs` flag, and one end-to-end
      engine test that a full FM program renders finite, non-silent, distinct audio through the
      opt-in path.
- [x] Spec (`docs/specs/synth-engine.md` s4.5), decision (D305), audio-remaining row 10,
      ROADMAP 7b.6, OPEN-QUESTIONS OQ22, `fm-banks-1-2.md` (new s10), emulation-coverage.md and
      firmware-flag-audit.md updated.
- [x] `cargo fmt`, `cargo clippy` (both default and pinned 1.100.0 toolchains), `cargo test
      --workspace`, `ruff check`/`format`, `check_tests.py`, `check_fw_derived.py` all pass.

## Out of Scope

- The hardware or full LLE-chain level clip itself (no FM clip exists; the LLE attempt needs the
  same multi-round FX-install protocol other rows used, not reproduced here).
- `x`'s real source (not found; the FM apply does not write it).
- A GUI firmware-panel switch for `--synth-fw-fm` (CLI/engine flag only in this PR).
- Any default flip (`fw_fm_voice` stays off everywhere).

## Summary of Changes

- `crates/nord-core/src/synth/fw_fm/voice.rs`: new `FmProgram` (layer-constant type, P/ARM words,
  table); corrected `X_DEFAULT` doc comment with the new evidence (kept at `0.2`); `FmVoice` is now
  `Copy`; `midi_of_freq` helper.
- `crates/nord-core/src/synth/fw_fm/stream.rs` (new): `FmVoiceStream`, a per-voice, `Copy`,
  no-table resampler from the native `F_SY` rate to the host rate (exact at `host_rate == F_SY`).
- `synth/mod.rs`, `synth/voice.rs`, `synth/voice_alloc.rs`, `synth/render.rs`, `synth_params.rs`:
  `SynthLayer::fw_fm_voice` / `fw_fm_program`, `SynthVoice::fw_fm`, the opt-in render path.
- `render_opts.rs`: `--synth-fw-fm` / `--no-synth-fw-fm`, `FirmwareOptions::synth_fw_fm`.
- Tests: `fw_fm` unit tests (voice, stream), `synth_params.rs`, `render_opts.rs`,
  `no_alloc_audio_path.rs` (opt-in path is allocation-free after warm-up),
  `engine/tests_program.rs` (full-program end-to-end render, differs from the legacy placeholder).
- Docs: `docs/specs/synth-engine.md` s4.5, `docs/DECISIONS.md` D305, `docs/research/fm-banks-1-2.md`
  s10, `docs/research/audio-remaining.md` row 10, `docs/ROADMAP.md` 7b.6, `docs/OPEN-QUESTIONS.md`
  OQ22, `docs/research/emulation-coverage.md`, `docs/research/firmware-flag-audit.md`.
