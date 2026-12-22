### D1116. The firmware's +/-2 Synth octave limit, opt-in `--synth-octave-limit`

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session, approved by the owner; the owner decides the default.
- **Context:** OQ79. The engine clamps at +/-3. Evidence [synth-octave-limit](../research/synth-octave-limit.md).
- **Decision:** `SynthLayer::octave_fw_limit` (default off) clamps new notes to +/-2.
- **Why:** Stored values -6, -3, -2 give the same key words, as do 2, 3 and 6.
- **Alternatives:** Change the default clamp (rejected: the split-keyboard case is not measured).
- **Impact:** `synth/{mod,voice_alloc}.rs`, `render_opts.rs`, `nord-tools/src/sweep_flags.rs`, spec `synth-engine.md`. Narrows OQ79.
