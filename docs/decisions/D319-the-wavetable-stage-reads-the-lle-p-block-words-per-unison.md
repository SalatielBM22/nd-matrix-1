### D319. The WAVETABLE stage reads the LLE P-block words per Unison; the wave table is the likely remaining gap (proposed)

- **Status:** proposed 2026-12-16 (D308 to D318 are taken on `main`; renumber if another branch merges first).
- **Decided by:** task of the parent session; owner to confirm.
- **Context:** the P block of stage `0x1247B6` (`1, 1` / `0.5, 0.5`) was `ASSUMED` (D303, D307 s2).
- **Decision:** (1) Read the words from PNO core 2 after the load of the 10 programs of D307 ([wave-lle-p-words](../research/wave-lle-p-words.md), `tools/wave_lle_words.py`, evidence inline in tests). (2) `fw_wave_words::WAVE_WORDS` holds the four Unison rows, tagged `VERIFIED`; `wave_bank_sample` mixes both lanes and applies `P[16]`. Unison 0 is one oscillator at weight 1 and `P[16] = 0.25`. (3) The native stage still misses the LLE record (AC rms 0.10..0.33 vs 0.44..1.10, no DC) because the table the ARM uploads is far longer than the registry record of the same wave id (15x for Broken Chip, the one pair measured). No default moves; D127 stays `proposed`.
- **Why:** the words are read, not fitted; the level gap is a table difference (OQ22), not a word.
- **Alternatives:** scale the native level to the LLE rms (rejected: hides the table gap).
- **Impact:** `synth/fw_wave_words.rs`, `fw_wave.rs`, `render.rs`, `tools/wave_lle_words.py`, [synth-engine](../specs/synth-engine.md) s4.4, OQ22.
