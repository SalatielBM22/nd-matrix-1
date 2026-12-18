---
# ns4-a11l
title: A:11 organ louder than piano in the plugin, cause and decision
status: completed
type: task
priority: normal
---

## Context

The owner reports that in the plugin the organ of A:11 (`NS4 Palette`) is much louder than the piano and not on the hardware. The second hardware video (`z0UQuhlwkWI`, A:11 plays 0 to 19 s) is the clip.

## Higher Goal

Find why, and decide with evidence whether the organ level law, `K` or the default `--organ-level` needs a change (D22).

## Acceptance Criteria

- [x] `zq_a11` segment: default, organ chain, piano chain, organ only, piano only, synth only, host-level variants against the hardware clip
- [x] Velocity (20 to 127) and chord matrix, program levels and plugin host levels
- [x] Opinion of agy (`gemini-4-neon-medium`) marked as hypothesis
- [x] Decision: no change to the law or defaults; cause found in the plugin (Levels group arming), OQ58
- [x] Research note, data JSON, D22 update, spec limit, test for the new tool
- [ ] Plugin per-parameter arming for Levels (follow-up, needs the owner's DAW check first)

## Out of Scope

Changing a default or the synth level (other sessions); running the plugin in a DAW.

## Summary of Changes

`docs/research/a11-organ-balance.md`, `docs/research/data/a11_organ_balance.json`, `tools/program_level_sweep.py` (+ test), `zq_a11` in `ref_video_z0uqu_segments.json`, OQ58, D22 update, `daw-plugin.md` known limit, pointer in `organ-piano-balance.md`. With the program levels organ minus piano is -26.1 dB (note 60, velocity 100); with the host levels the plugin writes once a level moves it is +9.0 dB at velocity 20 and -5.5 at 100.
