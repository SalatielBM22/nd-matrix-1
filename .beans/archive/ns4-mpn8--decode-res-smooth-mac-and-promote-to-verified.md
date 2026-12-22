---
# ns4-mpn8
title: Decode res-smooth MAC and promote to VERIFIED
status: completed
type: task
priority: normal
created_at: 2026-12-18T00:25:04Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
D317 left the resonance pass smoother rounding EMPIRICAL (1.9e-6 index).

## Higher Goal
Native synth equals the firmware LLE.

## Acceptance Criteria
- [x] MAC decoded from listing 0x1260BC (40-bit registers, truncating store, strip word 9)
- [x] W28 law decoded (half-even FIX)
- [x] Native bit-equal to oracle on 1800 passes, test fails without change
- [x] Tags VERIFIED, spec, D320, research note
- [x] PR merged

## Out of Scope
Default flip; pass period; LFO factor.

## Summary of Changes
See D320.

Reconciled 2026-12-22 against origin/main: The resonance smoother MAC and W28 law are decoded in crates/nord-core/src/synth/fw_res_smoother.rs, and native_smoother_equals_the_oracle_step_traces pins bit equality on 1800 passes. D320 and research/synth-res-mac.md tag the constants VERIFIED. Merged in PR #930.
