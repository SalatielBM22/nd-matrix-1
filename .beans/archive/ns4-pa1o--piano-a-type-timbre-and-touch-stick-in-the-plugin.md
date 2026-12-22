---
# ns4-pa1o
title: Piano A type, timbre and touch stick in the plugin editor
status: completed
type: bug
priority: normal
created_at: 2026-12-22T13:00:00Z
updated_at: 2026-12-22T13:00:00Z
---

**Context**: Issue #1157. In the VST3 editor, Category, Timbre Voicing and KB Touch of Piano A could not be changed. A click writes the `pianox_*_1` override, but the read-back refreshed Piano A from the global parameter only.

**Higher Goal**: The panel shows what the engine plays.

**Acceptance Criteria**
- [x] The read-back shows the Piano A overrides over the global selectors (`piano_a_shows_its_layer_overrides_over_the_global_selectors`, failed before the fix).
- [x] Organ A's model override is shown too (`organ_a_shows_its_model_override_over_the_global_model`).
- [ ] Confirmed in a DAW with the factory bank.

- [x] TIMBRE Neutral has a host switch, and a left-over override stays out after a load (D1187).

**Out of Scope**: The other parameters of an armed group still follow the host together (TD-21).

**Summary of Changes**: `editor/readback.rs` reads `pianox_{type,timbre,touch}_1` after the global values, and `organy_model_1` after `organ_model`; `pianox_neutral_{1,2}` added; overrides tracked per parameter (`program_hold/overrides.rs`, D1187); specs updated.
