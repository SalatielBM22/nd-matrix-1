---
# ns4-fx67
title: 'Modern UI: Layer Effects ON bypasses every layer (#967)'
status: completed
type: bug
created_at: 2026-12-20T00:20:00Z
updated_at: 2026-12-20T00:20:00Z
---

## Context
Issue #967: with the Effects section turned off in the plugin, pianos and organs still had reverb. Manual p.10: the Layer Effects section ON button "bypasses all effects". The Modern UI power button only set the racks of the tab in view (one slot on Org / Pno / Syn), so the other layers' reverb kept sounding. This is the most likely cause from the code (no DAW reproduction here).

## Higher Goal
The Effects ON button behaves like the hardware's LAYER EFFECTS ON.

## Acceptance Criteria
- [x] The power button sets all six racks, whatever tab is in view (`power_button_bypasses_every_rack_whatever_the_tab`).
- [x] The section reads as off when any rack is off (`one_bypassed_rack_means_the_section_reads_as_off`).
- [x] fmt, clippy `-D warnings` and `cargo test -p nord-gui` pass.

## Out of Scope
Per-layer bypass UI, the classic panel gate, reproducing the report in Reaper.

## Summary of Changes
`modern_ui/fx_modes.rs`, hover text in `bays/effects.rs`, spec `effects-and-routing.md`.
