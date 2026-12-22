---
# ns4-dfw5
title: Wire kCmpResponse and the delay feedback filter / ping-pong words
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
ROADMAP 7b.4 "FX wiring"; docs/research/synth-knob-laws.md s2 found the words with the Q16.16 cell.

## Higher Goal
The native chain runs the firmware words the ported routines need.

## Acceptance Criteria
- [x] Table of ported routines, connected or not, with measured error
- [x] The three word sets wired opt-in, with a null test against the oracle
- [x] No allocation or lock in the audio path; default render unchanged with a test
- [x] Specs and decisions D485, D486 (D362 for the response words)
- [x] Factory bank flip proposals (research note s7)

## Out of Scope
Default flips, `crates/nord-lle`, the whole delay routine.

## Summary of Changes
`fx/fw_delay_fb.rs`, three `FirmwareFx` switches and CLI flags, `tools/fx_delay_fb_words.py`, `tools/fx_wired_words_golden.py`, docs/research/fx-delay-feedback-words.md.
