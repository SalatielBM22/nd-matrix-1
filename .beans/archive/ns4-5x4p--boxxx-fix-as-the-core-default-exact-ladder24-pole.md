---
# ns4-5x4p
title: Boxxx fix as the core default (exact Ladder24 pole and oscillator constant ahead of the filter)
status: completed
type: task
priority: normal
created_at: 2026-12-21T01:33:11Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
Boxxx listening test (A core default, B with `--synth-ladder-rate --synth-osc-pre-filter`, C hardware): the owner judged B clearly better and approved making both the default (2026-12-21). D340 and D336 had left them opt-in because the 17-clip D22 guard failed.

## Higher Goal
Make the native core match the firmware and hardware; the LLE is the oracle.

## Acceptance Criteria
- [x] Both behaviours are the default in `FirmwareOptions` (`Default`, `--firmware-all`); `--legacy-all` and the new `--legacy-synth-ladder-rate` / `--legacy-synth-osc-pre-filter` (`ns4`, `program_sweep`) turn them off; tests: `synth/tests_boxxx_default.rs` (default hash equals the old flagged hash, legacy flags restore the old default hash), `render_opts.rs`, `sweep_flags.rs`.
- [x] The three regressing clips explained with numbers (rate: `leaky_stabs`; constant: `sweep_12db`, `sci_fi_80s`; 5-band score blind to the air band; `sweep_12db` recovers with `--synth-filter-gain`) in [boxxx-default-flip](../docs/research/boxxx-default-flip.md).
- [x] Guard re-run after the last edit: 17 clips (5-band mean 3.397 to 3.630 with the AG clips measured through `--ag-extra`, fails the letter of D22; 6-band 4.640 to 4.560), 384 programs (no NaN/Inf/new silence/peak above 1.0).
- [x] Boot recall compared with the LLE (PR 997 binary): the core layer A has the sub content, no core change needed.
- [x] D363, spec `synth-engine.md`, ROADMAP, listening set `C:\tmp\boxxx-default-listen`.
- [x] Owner confirmed the D22 exception 2026-12-21 (relayed by the main session): (5-band mean +0.233; `ag_zap_saw` is a fourth losing clip) when merging.

## Out of Scope
Refitting the P rows (needs a hardware recording); changing `SCORE_BANDS`; the LLE boot-recall default (PR 997).

## Summary of Changes
`FirmwareOptions` defaults, opt-outs, tests, docs. See D363.

Reconciled 2026-12-22 against origin/main: The exact Ladder24 pole and the oscillator constant ahead of the filter are the default, with legacy opt-outs (synth/tests_boxxx_default.rs). The regressions, guard numbers and boot recall comparison are recorded in docs/research/boxxx-default-flip.md. D363 records the owner-confirmed D22 exception; spec synth-engine.md and ROADMAP are updated.

Note: Refitting the sweep_12db / leaky_stabs P rows stays open (hardware recording), listed in the bean as Out of Scope.
