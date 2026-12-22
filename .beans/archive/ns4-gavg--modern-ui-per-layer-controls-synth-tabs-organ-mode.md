---
# ns4-gavg
title: 'Modern UI per-layer controls: Synth tabs, Organ model, Piano type, Live drawbars'
status: completed
type: task
priority: normal
created_at: 2026-12-20T22:24:49Z
updated_at: 2026-12-22T19:06:37Z
---

**Context**: PR 956 made the Modern UI follow the focused layer, but Synth Env / LFO / Arp / vibrato / priority values, Detune and the filter model were one global set (Detune and filter model also reached layer A only), the Organ MODEL and the Piano type / timbre / touch hit both layers, Drawbar Live never sent `LiveDrawbars`, and a program load filled only layer A.

**Higher Goal**: Every control of the Modern UI strips edits and shows the focused layer, like the hardware (manual p.18-37), and a program load fills all layers.

**Acceptance Criteria**
- [x] Synth tabs (Env, LFO, Arp, vibrato, priority), Detune and filter model hold per-layer values (`SynthTabs`, `SynthView.tabs`); Detune and filter model send `SynthParam::Detune` / `FilterModel` with the focused layer.
- [x] Organ MODEL per layer (`OrganEdit::LayerModel`, host `organy_model_{n}`).
- [x] Piano type, timbre and touch per layer (`PianoEdit::LayerCategory/LayerTimbre/LayerTouch`, host `pianox_type/timbre/touch_{n}` overrides, -1 follows the global).
- [x] Drawbar Live sends `LiveDrawbars` and edits `organ_ui.live_bars`.
- [x] Program load mirrors Synth B/C, Organ B and Piano B (`program_mirror.rs`).
- [x] Tests per change, spec `control-inventory.md` 9b.2 / 9b.3 updated.

**Out of Scope**: MIDI, Split, FX racks (the Syn FX tab stays the Synth A chain), per-layer Synth host parameters for Detune and filter model (none exist), GUI / DAW testing.

**Summary of Changes**: see the PR.

## Summary of Changes
Reconciled 2026-12-22 against origin/main: Synth tabs, Detune, filter model, Organ model, Piano type, timbre and touch are per layer (modern_ui/synth_tabs.rs, audio/edits/{organ,piano}.rs tests), Drawbar Live sends LiveDrawbars (modern_ui/bays/organ.rs), and program_mirror.rs fills all layers with tests. control-inventory.md 9b.2 documents it. Merged in PR #993.

Note: DAW and GUI testing were out of scope.
