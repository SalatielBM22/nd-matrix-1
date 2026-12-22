---
# ns4-w929
title: 'Issue 929: Mod 1 Wah / A-WAH ignore user edits and the Control Pedal'
status: in-progress
type: bug
priority: high
created_at: 2026-12-17T20:00:00Z
updated_at: 2026-12-17T20:00:00Z
---

## Context
Issue #929 (macOS arm64, standalone and AU): MOD 1 WAH and AutoWah give no wah on a bundle program (73 DarkFloydWah) and on factory A:62; CC 11 reaches Logic's Event List but the Ctrl Pedal morph indicator does not move. Evidence and causes: [D321](../docs/decisions/D321-a-loaded-programs-mod-1-follows-a-user-edit-the-ped-wah.md).

## Higher Goal
Mod 1 edits and pedals behave like the panel on a loaded program.

## Acceptance Criteria
- [x] Headless repro: factory A:62 (`kFx1Type` 6) differs from Mod 1 off and sweeps (zero-crossing rate 0.052 to 0.022); the bundle file is not local, so the type 9 program is synthesised in `engine::tests_wah_pedal`.
- [x] (a) PED wah follows CC 11 and the Triple Pedal Control function; the load sets PED for type 9 (test fails before).
- [x] (b) A user edit of Mod 1 type / rate / VARIATION / PED drops the raw words (GUI, `SetFxMod1`, plugin selectors).
- [ ] (c) Morph indicator in the AU: engine path verified (CC 11 on the Global channel moves `Telemetry::morph[1]`); a CC 11 on another MIDI channel is dropped by design (Global channel is fixed at 1 in the plugin). Needs the reporter's Logic channel.
- [ ] Hardware or ARM confirmation that PED follows the Control Pedal (`ASSUMED`).

## Out of Scope
A-WAH law (`--mod-fx-laws`, D314); Global MIDI channel parameter in the plugin.

## Summary of Changes
See D321.
