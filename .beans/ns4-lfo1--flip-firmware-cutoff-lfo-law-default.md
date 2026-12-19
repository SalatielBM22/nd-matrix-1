---
# ns4-lfo1
title: Flip the firmware cutoff LFO law to the default (D326)
status: completed
type: task
priority: high
---

## Context

PR 946 found A:17 Dual Gates dark because the default cutoff LFO law (`1 + 0.8 amount lfo`) is far shallower than the firmware law (`128 amount lfo` semitones, D207). `--synth-fw-env-law` fixed it but bundles the filter envelope law.

## Higher Goal

Default engine sounds like the hardware where a validated law exists, without breaking validated clips (D22).

## Acceptance Criteria

- [x] Bundled laws separated: LFO term (`fw_lfo_law`) vs envelope law (`fw_env_law`)
- [x] Synth validation set (17 clips) and Part A segments (17) with and without: mean better, no clip worse by 0.3
- [x] 384 factory programs rendered with and without: no NaN, silence or new clipping
- [x] LFO law default, `--legacy-synth-lfo-law` opt-out, tests, D326 accepted, spec, research note
- [x] Full AGENTS.md checks after the last edit

## Out of Scope

Filter envelope law default; Ladder24 host rate (PR 944).

## Summary of Changes

LFO term default on. Evidence in `docs/research/lfo-law-default-flip.md`, data `lfo_law_flip.json`. New `lfo_law_sweep` tool.

## Follow-up: parity audit (D327)

Every default-off synth law guarded on 17 hardware segments; only `--synth-res-smooth` passes and is now the default (`--legacy-synth-res-smooth`). Envelope law, ADR law, settled rates and `--synth-fw-filter` stay opt-in with the blocking clip named in `docs/research/firmware-laws-parity-audit.md`; OQ57 lists the unverified ones.
