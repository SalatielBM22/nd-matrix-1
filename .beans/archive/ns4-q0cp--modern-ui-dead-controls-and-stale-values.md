---
# ns4-q0cp
title: 'Modern UI: dead controls and stale values'
status: completed
type: task
priority: normal
created_at: 2026-12-20T13:36:17Z
updated_at: 2026-12-22T19:06:38Z
---

## Context
A sweep of crates/nord-gui/src/modern_ui found controls that change only local UI state and values that a program load never refreshes.

## Higher Goal
Every Modern UI control either edits the engine or says why it does not; the tabs show the loaded program.

## Acceptance Criteria
- [x] TAP sends a tempo (MasterBpm) after four taps (manual p.40)
- [x] SYNC chip removed (the plugin always follows the host tempo, no setting exists)
- [x] LIVE chip dimmed, slot chips removed, OQ66 records the gap
- [x] Bend range chips send SynthEdit::PstickRange; readouts use the real range
- [x] Dead fields deleted (arp_mode_idx, fx_amp_var, fx_comp_on, mod_rel, fx_mod1_var, fx_mod2_var)
- [x] Synth LFO / Mod Env / Arp tab values, FX chips and the clock BPM mirror the loaded program
- [x] Gates green, PR ready

## Out of Scope
Per-layer Synth/Organ/Piano controls (another session), the 16 arp step chips, Live Mode wiring.

## Summary of Changes
See the PR.

Reconciled 2026-12-22 against origin/main: PR #974 (merged, CI green) wires TAP to MasterBpm and the bend range chips to PstickRange, and removes the dead fields. The tabs and chips follow a program load (modern_ui/program_mirror.rs tests). The LIVE chip is dimmed and OQ66 records the gap.
