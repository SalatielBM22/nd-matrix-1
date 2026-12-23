### D1240. The glide speed is read from the DSP; opt-in `--synth-glide-law`

- **Status:** proposed 2026-12-23
- **Decided by:** the synth session; owner to confirm and to decide the default flip.
- **Context:** The engine's glide is `(knob/10)^2 * 2 s` per octave (`ASSUMED`). PNO core 2 reads the Glide word at note time and computes the step from a geometric rate table and the interval ([synth-glide-law](../research/synth-glide-law.md)).
- **Decision:** `SynthLayer::glide_law` latches `T(knob) * (0.47 + 0.03 D)` semitones per pass per voice when the target changes. Which notes glide (Mono, Legato) stays the engine's rule. The default is unchanged.
- **Why:** The law is exact and reproducible, but at mid knob it is about four times faster than the current default, so the default waits for the owner.
- **Alternatives:** Flip the default now (rejected: audible change); commit the DSP rate table (rejected: D128, and two fitted numbers give it within 4e-7).
- **Impact:** `synth/fw_glide.rs`, `synth/voice_alloc.rs`, `synth/render.rs`, `render_opts.rs`, `nord-tools/src/sweep_flags.rs`, `tools/lle_glide_law.py`, spec `synth-engine.md`.
