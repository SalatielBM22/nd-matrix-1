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

**Out of Scope**: Neutral timbre has no host value; overrides left over after a preset load.

**Summary of Changes**: `editor/readback.rs` reads `pianox_{type,timbre,touch}_1` after the global values, and `organy_model_1` after `organ_model`; `docs/specs/daw-plugin.md` updated.
