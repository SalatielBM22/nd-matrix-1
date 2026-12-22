---
# ns4-i50q
title: Fix nord-tools tests after the delay filter and B3 wheel law flip
status: completed
type: bug
created_at: 2026-12-22T19:46:46Z
updated_at: 2026-12-22T19:46:46Z
---

## Context
PR 1152 made the delay feedback filter and, with an OS update file, the B3 wheel law defaults. Three nord-tools tests on main still expected them off.

## Higher Goal
cargo test -p nord-tools is green with and without the OS update file.

## Acceptance Criteria
- [x] FX_SWITCHES lists no switch that is already on by default (done on main by PR 1208, `no_delay_fb_filter`)
- [x] synth_census and parity_variants tests compare against the resolved default
- [x] Passes with and without NS4_WAVE_TABLES

## Out of Scope
Other switches missing from FX_SWITCHES.

## Summary of Changes
- full_census/same_input.rs: PR 1208 fixed the switch list first; its version is kept unchanged.
- The two tests use FirmwareOptions::from_args(&[]) as the default, so the file backed law matches.
