---
# ns4-8hex
title: 'Synth filter facts 1: stage unit F vs 2F (calls per pass, pass period)'
status: completed
type: task
priority: normal
created_at: 2026-12-01T12:54:49Z
updated_at: 2026-12-01T13:16:59Z
---


**Context** D121 counted 16 stage calls per pass; the stage sample rate (F or 2F) decides fc = F atan(R)/pi or 2F atan(R)/pi. **Higher Goal** replace the fitted type factors by measured laws (OQ22). **Acceptance Criteria** - [x] pc hits of the five stage entries re-counted with a voice word - [x] unit F/2F answered with the check named - [x] note in docs/research/synth-filter-open-facts.md. Out of Scope: flipping any default (D22), GUI/LLE PRs, committing firmware bytes (D20, D128). **Summary of Changes** 

## Summary of Changes

Stage entries re-counted with a voice word: 16 calls per pass for all six; base rows give unit 1.000 at 2F (test `oracle_base_rows_give_the_unit_one_at_two_f`). See `docs/research/synth-filter-open-facts.md` s2, D276.
