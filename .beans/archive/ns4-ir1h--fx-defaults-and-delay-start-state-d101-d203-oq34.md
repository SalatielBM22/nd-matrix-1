---
# ns4-ir1h
title: FX defaults and delay start state (D101, D203, OQ34)
status: completed
type: task
priority: normal
created_at: 2026-12-08T13:00:39Z
updated_at: 2026-12-08T13:26:59Z
parent: ns4-trkb
---

## Context
audio-remaining row 14 (D101, D203, fx-defaults-fw flip proposal, OQ34). 8 chain defaults differ from the ARM edit table (opt-in --fx-defaults firmware). Open: delay start state in the LLE and the flip proposal.

## Higher Goal
Verify the delay start state in the ARM+SHARC LLE, re-run the default comparison on current main, and prepare the evidence file for the owner's flip decision without flipping defaults.

## Acceptance Criteria
- [x] Delay start state verified in the LLE (ARM boot/init/delay install)
- [x] Default comparison re-run on current main (fx_defaults_vs_fw / fx_defaults_boot)
- [x] Research note updated with recommendation and evidence for the owner's flip decision (no default flipped)
- [x] OQ34 answered or narrowed, specs and audio-remaining row 14 synced
- [x] Unit tests added and all quality gates pass

## Out of Scope
- Flipping any default in nord-core

## Summary of Changes
- Extended tools/fx_defaults_boot.py (+ 2 unit tests in tools/tests/test_fx_defaults_boot.py) to recover kDlyMix = [64] and kDlyFbkAmt = [64] across all 5 Core 1 delay instances in boot_log.jsonl.
- Verified in the ARM LLE (settled.snap) that all 12 FX units start at kDlyEnable = 0, kDlyRateClkDiv = 11008, kDlyMix = 64, kDlyFbkAmt = 64, and editing kDlyRateClkDiv on unit 3 (0xB289A) sends c[0x16] = 10850.0 (250.0 ms at 43.40234 kHz) as the previous tap time.
- Re-ran fx_defaults_vs_fw on origin/main (bd4d65a55): docs/research/data/fx-defaults-flip.csv is bit-identical (0 diffs).
- Updated docs/research/fx-defaults-flip.md, docs/DECISIONS.md (D307 accepted), docs/OPEN-QUESTIONS.md (OQ34 narrowed), docs/research/audio-remaining.md (row 14), and docs/specs/effects-and-routing.md.
