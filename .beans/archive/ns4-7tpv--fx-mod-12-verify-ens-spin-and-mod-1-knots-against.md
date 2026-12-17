---
# ns4-7tpv
title: 'FX Mod 1/2: verify ENS, SPIN, and Mod 1 knots against ARM and LLE FX stage'
status: completed
type: task
priority: normal
created_at: 2026-12-08T13:02:21Z
updated_at: 2026-12-08T13:33:03Z
parent: ns4-trkb
---

## Context

ENS and SPIN go through FwLawStage (D95, D100); Mod 1 RM/A-WAH use 44 knots (fw_mod1_dense.rs, D100), while A-PAN/TREM/WAH/PUMP use 11 samples. audio-remaining row 6 notes ENS/SPIN and Mod 1 knots rest on partial evidence.

## Higher Goal

1:1 audio parity for Modulation FX (Mod 1 and Mod 2) against real Nord Stage 4 OS v1.66.

## Acceptance Criteria

- [x] Verify ENS, SPIN, and Mod 1 amount/rate laws across all 0..127 values and unit kinds (organ/piano/synth) against the ARM edit tables
- [x] Verify ENS, SPIN, and Mod 1 against the LLE FX stage (sharc-fxlive) over a dense grid
- [x] Fix any verified law/scaling gaps (opt-in if behaviour changes) or document gaps
- [x] Add unit tests, update specs/decisions/research/ROADMAP
- [x] Pass all CI quality gates

## Out of Scope

- Default flips (require owner OK)
- FX core 2, Leslie, Vox, SY pitch entry e

## Summary of Changes

See D314 (`docs/DECISIONS.md`), `docs/research/fx-mod1-validation.md` s4, `docs/research/fx-mod2-validation.md` s7, and `docs/specs/effects-and-routing.md`. Opt-in `--mod-fx-laws` (`FirmwareFx::mod_fx_laws`) fixes SPIN `c[-17] = 0x21d2b` + phase/ramp scaling, ENS `c[6], c[7], c[10]` delay scaling, RM `c[-32]` 128-entry table, and A-WAH `(v / 256)^2`; `fx_live_native` (`mod1`) sets `pump = true`.
