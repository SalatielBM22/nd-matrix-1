---
# ns4-jfr9
title: 'Synth filter facts 2: LFO scale into cutoff and resonance with a sounding voice'
status: completed
type: task
priority: normal
created_at: 2026-12-01T12:54:49Z
updated_at: 2026-12-01T13:16:59Z
---


**Context** D121 measured the resonance only at idle LFO; D207 left the running LFO scale open. **Higher Goal** OQ22. **Acceptance Criteria** - [x] live ARM stream run with LFO depth word, key on, filter envelope - [x] LFO word range and W28 read per pass - [x] statement of what could not be measured. Out of Scope: flipping any default (D22), GUI/LLE PRs, committing firmware bytes (D20, D128). **Summary of Changes** 

## Summary of Changes

LFO depth word verified; running LFO scale not measurable in the harness (core 1 rate path), at most 1.5 semitone on A:27; recorded as open in the note s3 and OQ22.
