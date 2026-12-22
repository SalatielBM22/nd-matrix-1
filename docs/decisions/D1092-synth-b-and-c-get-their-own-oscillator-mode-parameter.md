### D1092. Synth B and C get their own oscillator mode parameter in the plugin

- **Status:** proposed 2026-12-22.
- **Decided by:** user request (follow-up to #1071).
- **Context:** the plugin had one `synth_osc_mode` for three layers (D16). A sample picked on B or C therefore switched all three, and released a loaded program's hold on every Synth setting.
- **Decision:** add `synth_b_osc_mode` and `synth_c_osc_mode` (`0` Follow, the default, then Analog, Wavetable, FM, Samples), each in its own hold group (bits 30 and 31). `synth_osc_mode` stays Synth A's mode and the value followed. An editor write of the new parameters arms their group. A pick raises a layer only from level 0.
- **Why:** existing ids, ranges, projects and automation keep their meaning; a layer can differ without taking the other two, or the program's filter and envelope, with it.
- **Alternatives:** three new per-layer ids replacing the shared one (rejected: breaks saved automation); the new ids inside the Synth hold group (rejected: a pick would release cutoff, envelope and drive).
- **Impact:** `nord-plugin` (`params.rs`, `core_sync.rs`, `program_hold/group.rs`, `editor/`), [daw-plugin](../specs/daw-plugin.md). `hold_armed` is now full (32 of 32 bits): another group needs a wider field. A pick on A still releases the Synth hold, as before.
