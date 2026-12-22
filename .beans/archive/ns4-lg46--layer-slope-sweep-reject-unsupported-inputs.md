---
# ns4-lg46
title: 'Layer slope sweep: reject piano-B-only programs and a foreign stand-in sample'
status: completed
type: bug
priority: normal
created_at: 2026-12-22T01:20:00Z
updated_at: 2026-12-22T01:20:00Z
parent: ns4-tg1t
---

**Context**: review findings on PR #1041 left as a follow-up.

**Higher Goal**: the sweep never reports a comparison of two different layers or sounds.

**Acceptance Criteria**
- [x] A program with only piano B enabled is rejected.
- [x] A `--sample` that differs from the stand-in the native render names is rejected.

**Out of Scope**: measuring piano B on the LLE; other stand-in samples.

**Summary of Changes**: `tools/lle_layer_slopes.py` (`active_layer`, `check_standin`), tests, one sentence in [lle-layer-gain-slopes](../../docs/research/lle-layer-gain-slopes.md). Published data unaffected.
