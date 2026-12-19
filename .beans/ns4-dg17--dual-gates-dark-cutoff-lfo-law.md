---
# ns4-dg17
title: A:17 Dual Gates is dark, quiet - cause is the default cutoff LFO depth law
status: completed
type: task
priority: normal
---

## Context

The second reference video (PR 943) showed A:17 Dual Gates 14 dB quieter and 27 dB darker above 3 kHz than the hardware.

## Higher Goal

Find whether a code defect or a law explains the gap, without changing a default without evidence (D22).

## Acceptance Criteria

- [x] Variants rendered against the hardware clip with the repo flags and program edits
- [x] Level separated from tilt, LFO scale scanned
- [x] Research note, data JSON, decision D326, spec line, test
- [x] No default changed

## Out of Scope

Flipping `--synth-fw-env-law`; Boxxx synth level (PR 944).

## Summary of Changes

Cause: default cutoff LFO law `1 + 0.8 amount lfo` against firmware `128 amount lfo` semitones. `--synth-fw-env-law` takes the clip score 18.79 to 3.62. See `docs/research/dual-gates-cutoff-lfo.md`, D326.
