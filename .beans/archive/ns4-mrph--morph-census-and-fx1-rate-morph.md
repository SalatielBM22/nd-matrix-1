---
# ns4-mrph
title: 'Morph slots: factory census, fraction law, Fx1 rate morph on the firmware Mod 1 stages'
status: completed
type: task
priority: normal
created_at: 2026-12-22T09:00:00Z
updated_at: 2026-12-22T09:00:00Z
---

## Context
`docs/research/audio-remaining.md` row 22 left the morph slots partly open (organ drawbar, delay rate and Leslie speed, arp rate and range, physical wheel and pedal). No census read the depths the firmware loads over the factory bank.

## Higher Goal
The native core plays the Morph of every factory program as the firmware does.

## Acceptance Criteria
- [x] Firmware census of the morph depths over the 384 factory programs, compared with the engine
- [x] Fraction law of each morphed target measured on the ARM
- [x] Verified gaps ported opt-in (`--fx-mod1-rate-morph`; arp range under `--synth-arp-range-law`), default output unchanged
- [x] `docs/research/morph-census.md` with the per parameter table and program counts

## Out of Scope
Changing a default; Fx2 rate and amount rounding; the Osc Env Amount path on analog waves; panel wheel and pedal jack hardware.

## Summary of Changes
Tools `arm_morph_census.py`, `arm_morph_compare.py`, `arm_morph_fraction.py`, the `morph_engine_census` binary, `FirmwareFx::mod1_rate_morph`, the arp range Morph (decode and `SynthMorphSet` slot 6; Up / Down / Up-Down only, so inaudible on FM Harpies, which uses ZIG ZAG) and the research doc.
