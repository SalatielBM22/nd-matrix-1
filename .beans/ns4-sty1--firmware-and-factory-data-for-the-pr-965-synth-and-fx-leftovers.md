---
# ns4-sty1
title: 'Firmware and factory-bank data for the PR 965 Synth and FX leftovers: sample preset, dynamics, PSTICK, Ring Mod carrier'
status: completed
type: task
priority: normal
created_at: 2026-12-20T13:00:00Z
updated_at: 2026-12-20T18:00:00Z
parent: ns4-mnl1
---

## Context
PR 965 fixed a manual-vs-code audit of Synth and Effects without firmware or the factory bank, so several values stayed `ASSUMED` or unimplemented. This stacked branch checks each item against the Factory Restore RevK v1.66 bank, the unpacked OS v1.66 image and the oracle-exact FX port.

## Higher Goal
Every constant the manual leaves open carries real evidence, or an honest `ASSUMED` tag and an open question that says what would settle it.

## Acceptance Criteria
- [x] 1. Per-sample preset: decode the `\0sty` chunk (amp velocity, release, vibrato rate), apply it per sample on every normal load (drawer, Program list, files), KEEP EDITS and program loads keep the stored values
- [x] 2. A program load keeps the stored `kSmpDynamic` (4 values, value 3 = both options, ASSUMED); the constants `NO_DYN_VELOCITY` and `FAST_ATK_SKIP_SEC` stay unsourced (OQ78)
- [ ] 3. Unison on FM and neighbouring-sample unison (blocked, OQ80)
- [x] 4. PSTICK range is a signed entry of the firmware list (`-12`, `-24` invert the bend, ASSUMED); GUI list and engine; the plugin range parameter keeps `1..12`
- [ ] 5. Octave per-zone limit (blocked, OQ79: the factory bank stores only -2..2, the ARM clamp is not traced)
- [x] 6. Ring Mod carrier scale measured on the oracle-exact port (`word x F / 2^32`, 2.33 Hz to 2.66 kHz, VERIFIED within 2 %); additive plugin parameter `mod1_carrier` (the shipped `mod1_rate` cannot change, `param-ids.snapshot`); residual and RATE 0 open (OQ82)
- [ ] 7. OSC CTRL on WAVE and PURE pulses in the load path (not changed, OQ67 updated with the factory counts)
- [ ] 8. Vibrato Amount range per sample (blocked, OQ81)

## Out of Scope
ARM tracing of the sample loader, the per-sample vibrato depth and the Octave clamp; hardware clips of the Ring Mod knob end stops; the modern RATE knob range in `modern_ui/bays/effects.rs` (0.1..10 Hz clamp; the plugin editor mapping onto `mod1_carrier` is done, `editor/sink.rs`).

## Summary of Changes
See the pull request and D348. New research notes `sample-style-chunk.md` and `fx-ring-mod-carrier.md`, tool `sample_style_probe` and `tools/sample_style_decode.py`, open questions OQ77 to OQ82.
