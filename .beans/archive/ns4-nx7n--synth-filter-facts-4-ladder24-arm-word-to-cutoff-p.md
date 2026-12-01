---
# ns4-nx7n
title: 'Synth filter facts 4: Ladder24 ARM word to cutoff position, opt-in --synth-ladder-law'
status: completed
type: task
priority: normal
created_at: 2026-12-01T12:54:50Z
updated_at: 2026-12-01T13:17:00Z
---


**Context** the Ladder24 type factor 0.8 is fitted; D207 found the stage reads the linear ramp R as its position. **Higher Goal** OQ22. **Acceptance Criteria** - [x] pole and corner of the stage over the panel knob - [x] opt-in flag with unit tests, default unchanged - [x] clip rescore of the ladder clips. Out of Scope: flipping any default (D22), GUI/LLE PRs, committing firmware bytes (D20, D128). **Summary of Changes** 

## Summary of Changes

ARM word to ramp position to pole table is VERIFIED (`docs/research/data/synth-ladder-law.csv`, `tools/synth_ladder_law.py`); opt-in `--synth-ladder-law` (`synth/fw_ladder_law.rs`); 12-clip mean 2.393 to 2.353, no default flips (D276).
