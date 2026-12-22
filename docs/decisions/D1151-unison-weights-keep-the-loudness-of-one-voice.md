### D1151. `--synth-unison-weights` keeps the loudness of one voice (`sqrt(2 / N)`), analog and wavetable only

- **Status:** proposed 2026-12-22
- **Decided by:** task of the parent session (fix the consumer, not the verified values); owner to confirm.
- **Context:** D178 gave every partner voice a gain of 1.0. The factory sweep moved by up to 6 dB with one new clipping program ([optin-batch-measurement](../research/optin-batch-measurement.md)). The ARM also lowers `P[16]` to `0.25 / sqrt(2)` at Unison 2 and 3 ([synth-unison-loudness](../research/synth-unison-loudness.md)).
- **Decision:** with the switch a partner voice has gain `sqrt(2 / N)` (`synth_tables::unison_voice_gain`). Sample layers keep the default sum. This replaces the gain of D178 item (2) and applies wherever the switch is set, `--synth-oracle` included. No default changes.
- **Why:** four LLE renders (Unison 0..3) lie within 1.0 dB of each other; the native switch is now within 1.4 dB of them (3 dB high at Unison 2 and 3 before).
- **Alternatives:** keep 1.0 and lower the rows (rejected: the missing factor is a firmware word); apply the gain to Samples too (rejected: no word known).
- **Impact:** `synth_tables.rs`, `synth/render.rs`, spec. Unison 2 and 3 are 3 dB quieter than before under the switch; D194 clip and census figures for the weights need a rerun. `render_hash` unchanged.
