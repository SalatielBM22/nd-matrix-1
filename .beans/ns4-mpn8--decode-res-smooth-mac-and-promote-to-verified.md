---
# ns4-mpn8
title: Decode res-smooth MAC and promote to VERIFIED
status: in-progress
type: task
created_at: 2026-12-18T00:25:04Z
updated_at: 2026-12-18T00:25:04Z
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
- [ ] PR merged

## Out of Scope
Default flip; pass period; LFO factor.

## Summary of Changes
See D320.
