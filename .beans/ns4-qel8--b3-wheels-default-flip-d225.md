---
# ns4-qel8
title: B3 Wheels default flip (D225)
status: completed
type: task
priority: normal
created_at: 2026-12-18T00:04:07Z
updated_at: 2026-12-18T00:24:46Z
---

## Context
Owner approved the `B3Wheels` default flip of D225 (relayed by the coordinating session, 2026-12-17). [b3-flip-decision](docs/research/b3-flip-decision.md) recommends: flip with the organ level `K = 2.8` and the engine rotary, without the firmware Leslie and its tail (D309). Template: D292 (Vox).

## Higher Goal
The core organ sound matches the LLE (firmware): on the 16 factory B3 programs the `b3w + K` mean level gap is -1.65 dB (MAE 3.85) and the 2-8 kHz share error +1.18 dB (MAE 5.38), against `default` +0.52 / +7.63.

## Acceptance Criteria
- [x] `OrganModel::B3.default_tone_source()` is `B3Wheels`; `ModelDefault` on B3 takes the `Firmware` level law (`K = 2.8`)
- [x] Opt-out `legacy_b3` / `--legacy-b3` (`--legacy-all` sets it, `--firmware-all` clears it, GUI Classic preset)
- [x] D225 Status and Decided by updated, organ-engine spec and provenance tags updated, ROADMAP checkboxes ticked
- [x] `render_hash` and golden re-baselined, changed segments and organ before/after magnitude listed in the PR
- [x] Unit test that fails without the change
- [x] All checks of AGENTS.md "Checks before pushing" green (CI toolchain 1.100.0)

## Out of Scope
The lp24 flip (D314, separate PR); firmware Leslie + tail as a default (D128, D306); the high-drawbar 2-8 kHz deficit and the `70s Rock` amp stage; Farfisa.

## Summary of Changes
- `OrganModel::B3` defaults to `ToneWheelSource::B3Wheels` with the firmware level law (`K = 2.8`); `legacy_b3` / `--legacy-b3` restores the pre-D225 render (`--legacy-all` sets it, `--firmware-all` clears it, GUI Classic preset sets it).
- Tests: `the_b3_default_is_the_generator_with_k_and_legacy_b3_opts_out`, `legacy_b3_is_the_opt_out_of_the_b3_wheels_default`, GUI preset assertion; Legacy-path unit tests pin `legacy_b3 = true`; `b3_source_tests` pin the generator level with `OutputLevel::Legacy`.
- `golden_render` re-baselined: `engine` and `organ` change, `synth`, `piano`, `fx` byte identical. `a_loaded_program_sounds_like_the_program_not_like_the_defaults` compares samples instead of summed energy (the two energies coincided within 2 % after the flip).
- `tools/b3_flip_table.py`: `legacy_b3` variant, `K = 1` variants pinned with `--organ-level legacy`; `docs/research/data/b3-flip-table.csv` regenerated (the old rows reproduce to the second decimal).
- Docs: D225 (Status, Decided by, Update 2026-12-17), D309 note, organ-engine spec 2 / 3.1.5 / 3.1.6 / 3.1.9, ROADMAP, b3-flip-decision status.
