---
# ns4-m1dv
title: 'Manual-vs-code audit: MIDI CC map, Program Change wiring, Extern, pedals'
status: in-progress
type: task
priority: normal
created_at: 2026-12-19T12:00:00Z
updated_at: 2026-12-19T12:00:00Z
---

## Context
A manual-vs-code audit found MIDI, Menus and Program divergences from the Nord Stage 4 manual (OS v1.6x p.13-14, p.40-44, p.54-57, p.60-64, Appendix II p.68-70). The PDF is not available in the cloud session, so the manual quotes in the task and `docs/specs/midi-and-control.md` are the evidence.

## Higher Goal
The emulator answers the same MIDI controllers, Program Changes and pedal functions as the hardware.

## Acceptance Criteria
- [x] 1. Incoming CC map follows Appendix II (CC59 / 60 filter, CC108 rotary, CC85 Mod 1 Amount, CC8 Layer Scene, CC82 / CC115 focus numbers, CC117 compressor `ASSUMED`); spec section 3 tagged; Bank LSB range corrected
- [x] 2. CC7 Volume received and classed as a Dev CC
- [x] 3. Extern Bank Select MSB / LSB have an Off state (default Off)
- [x] 4. Program Change in (standalone and plugin) and out wired through the `HostRequests` mailbox
- [x] 5. Extern Send On Load on program load; Program Up / Down consumed by the host; SW A runs all ten choices
- [x] 6. PANIC releases Extern notes and the keyboard out notes
- [ ] 6b. Synth arpeggiator drives Extern output (not contained, not started)
- [x] 7. TP-1 lists no longer offer Control
- [x] 8. Program Transpose decoded from `.ns4p` (bits 30..34, ARM recall; apply is opt-in, docs/research/program-transpose.md)
- [ ] 9. Preset browser Cancel revert and Store audition (OQ66)
- [ ] 10. Live Mode initial copies, instant store and Modern UI LIVE chips (OQ66)
- [ ] 11. Master Clock KBS, external MIDI clock, tempo range alignment (OQ65)

## Out of Scope
Split / routing, Synth / FX work and the Modern UI layer focus (other sessions). NRPN parameter map.

## Summary of Changes
`crates/nord-core/src/midi.rs`, `engine/{midi_dispatch,midi_menu,extern_out,midi_out,program,program_ops,pedals,host_requests,telemetry_cell}.rs`, `nord-gui` audio / library / Program bay, `nord-panel/src/menus/{pedal,extern_menu}.rs`, `nord-plugin/src/lib.rs`, `docs/specs/midi-and-control.md`, `docs/OPEN-QUESTIONS.md`.
