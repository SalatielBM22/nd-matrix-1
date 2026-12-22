---
# ns4-rstp
title: Rotor stop angles and names from the ARM
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
`organ/rotor_stop.rs` guessed the angles of the six rotor stop positions and two of their names.

## Higher Goal
Settle ASSUMED organ values the firmware can answer.

## Acceptance Criteria
- [x] Names and angles read from the ARM, with a tool and a test.
- [x] `STOP_ANGLE_RAD` uses them; default (`Free`) unchanged.

## Out of Scope
Stop value 7, braking rates, absolute phase of Front Center.

## Summary of Changes
Angles are 0, ±45, ±135, 180 degrees (were 0, ±60, ±120, 180). All six names VERIFIED. Note: `docs/research/organ-rotor-stop.md`.
