---
# ns4-2d9y
title: 'Env To Pitch default flip (D322): --synth-osc-env-morph'
status: completed
type: task
priority: normal
created_at: 2026-12-18T03:17:28Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
The ablation of 2026-12-17 (PR #926) showed the firmware Env To Pitch law closer to the ORG core 2 oracle on 9 of 9 resolved layers. The owner approved the flip in chat on 2026-12-18, accepting oracle-only evidence.

## Higher Goal
Audio 1:1 with the hardware: the verified pitch law is what a user hears by default.

## Acceptance Criteria
- [x] Default on in FirmwareOptions, firmware_all and Stage4Engine; --legacy-synth-osc-env-morph and --legacy-all opt out bit for bit
- [x] Tests: default, opt-out, +48 st vs +12 st path, sweep flag, GUI preset
- [x] 384-program sweep with and without the opt-out: exactly 9 programs change, golden unchanged
- [x] D322, OQ54 (Lyle Lead J3 B), spec, audit row, ROADMAP
- [x] All AGENTS.md checks and CI green

## Out of Scope
Hardware clips, the layer-enable decode, level and spectrum parity of synth layers.

## Summary of Changes
See D322.

Reconciled 2026-12-22 against origin/main: The firmware Env To Pitch law is the default, with `--legacy-synth-osc-env-morph` and `--legacy-all` as opt-outs (D322). PR #935 merged with all checks green.
