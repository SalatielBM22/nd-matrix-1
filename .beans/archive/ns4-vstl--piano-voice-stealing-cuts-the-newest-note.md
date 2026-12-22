---
# ns4-vstl
title: A full piano voice pool cuts the note just played
status: completed
type: bug
priority: normal
created_at: 2026-12-22T21:00:00Z
updated_at: 2026-12-22T21:00:00Z
---

**Context**: Issue #1217. Held sampled voices tie at env 1.0, so every new note took the same slot.

**Higher Goal**: Fast playing keeps the latest notes sounding.

**Acceptance Criteria**

- [x] Equal scores give up the oldest voice (test `a_full_pool_steals_the_oldest_voice_first`).
- [ ] Confirmed by ear in a DAW.

**Out of Scope**: Running it in a DAW.

## Summary of Changes

Voices carry a start serial (`piano.rs`, `piano/extra_voice.rs`); spec piano-engine.md s8. The cap stays at 64 voices per layer.
