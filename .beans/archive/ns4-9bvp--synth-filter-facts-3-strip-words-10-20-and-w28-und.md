---
# ns4-9bvp
title: 'Synth filter facts 3: strip words 10, 20 and W28 under ADR and LFO'
status: completed
type: task
priority: normal
created_at: 2026-12-01T12:54:49Z
updated_at: 2026-12-01T13:16:59Z
---


**Context** D121 found strip words 10 and 20 add nothing at idle. **Higher Goal** OQ22. **Acceptance Criteria** - [x] W28 per pass against the one-pole smoother with envelope and LFO depth active - [x] confirmed or refuted. Out of Scope: flipping any default (D22), GUI/LLE PRs, committing firmware bytes (D20, D128). **Summary of Changes** 

## Summary of Changes

`W28` equals the pass smoother to 0.0002 index through key, envelope and LFO depth on the live A:27 stream (note s3).
