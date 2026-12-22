### D1122. FM Unison from the ARM words, opt-in `--synth-fm-unison`

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session, approved by the owner; the owner decides the default.
- **Context:** OQ80. FM ignores Unison (gap G04). Evidence [synth-fm-unison](../research/synth-fm-unison.md).
- **Decision:** `SynthLayer::fm_unison` (default off) plays detuned, panned copies of the FM voice with the captured ratios and levels.
- **Why:** The ARM writes the analog unison ratio pairs for FM too, with a 1 / sqrt(2) level for four voices.
- **Alternatives:** Flip the default now (rejected: the copies are of a placeholder voice); run four firmware FM streams (rejected: too large per voice).
- **Impact:** `synth/{fm_unison,mod,render,voice,voice_alloc}.rs`, `render_opts.rs`, `nord-tools/src/sweep_flags.rs`, spec `synth-engine.md`. Narrows OQ80.
