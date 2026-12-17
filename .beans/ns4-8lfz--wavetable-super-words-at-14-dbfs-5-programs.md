---
# ns4-8lfz
title: Wavetable / SUPER words at +14 dBFS (5 programs)
status: completed
type: task
created_at: 2026-12-07T19:34:33Z
updated_at: 2026-12-07T19:34:33Z
---

**Context**
Chain tap census rerun (PR 871, docs/research/chain-tap-census.md, audio-remaining row 24).

**Higher Goal**
Close the census gap causes.

**Acceptance Criteria**
- [x] Dance Lead, Gravity Whl, Super Org Punch, Scream Lead AT, Shiny Synth Keys. Brief: docs/research/chain-tap-census-followups.md
- [x] Cause per program, opt-in fix or research note (census rerun not needed: no code change)

**Out of Scope**
Default flips without the owner's OK.

**Summary of Changes**
Research note docs/research/wavetable-window-scale.md and D307: the 10 wavetable-uploading programs read the pre-filter stage record (SUPER 2..4 DC, WAVETABLE onset spike); no forward bug, no code change.
