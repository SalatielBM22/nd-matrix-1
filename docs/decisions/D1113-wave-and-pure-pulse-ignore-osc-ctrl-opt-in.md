### D1113. WAVE and PURE pulse sounds ignore Osc Ctrl behind `--synth-fixed-osc-ctrl`

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session, approved by the owner; the owner decides the default.
- **Context:** OQ67. The program load maps the stored Osc Ctrl onto the wave position and pulse width; the manual says it has no effect there. Evidence [synth-osc-ctrl-fixed](../research/synth-osc-ctrl-fixed.md).
- **Decision:** `SynthLayer::osc_ctrl_fixed` (default off) makes WAVE sounds play position 0 and PURE pulses keep their table width. The decoded fields and the export are unchanged.
- **Why:** The DSP stages never read the spread word, and the pulse width is a per-type table word.
- **Alternatives:** Drop the mapping at load (rejected: breaks the export round trip); flip the default now (rejected: changes how WAVE programs sound).
- **Impact:** `synth/{mod,render,tests_fixed_osc_ctrl}.rs`, `synth_params.rs`, `render_opts.rs`, `nord-tools/src/sweep_flags.rs`, spec `synth-engine.md`. Answers OQ67.
