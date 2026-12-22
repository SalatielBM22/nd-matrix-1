### D178. Analog unison lane weights: native is 3 / 6 dB low; opt-in `--synth-unison-weights`; `--synth-fw-filter` rescore does not shrink the gap

- **Status:** proposed 2026-11-20
- **Decided by:** the task of the parent session ([synth-unison-level](../research/synth-unison-level.md)); owner to confirm. Renumber on merge if D178 is taken.
- **Context:** D140 measured the native analog unison `2.4 .. 8.3 dB` below the oracle lane. D121 scored `--synth-fw-filter` 3.36 against 2.18.
- **Decision:** (1) The gap is structural: the firmware lane mix has fixed unit-norm weights (`0.92388` / `0.38268`) and no `1/sqrt(N)` term, native normalises by `1/sqrt(N)`: `+3 dB` (unison 1), `+6 dB` (unison 2, 3). The rest is the beat term of the oracle window (ASSUMED). (2) Opt-in `--synth-unison-weights` (per-voice gain 1.0) and `--synth-unison-gain <0.05..8>`. (3) 12 clip rescore on this build: default 2.415, `--synth-fw-filter` 3.652 (gap not shrunk), unison weights move `synth_leaky` -4.64 to +1.05 dB and `synth_phat3` -3.86 to -0.86 dB; `synth_crunch` gets louder (its SHAPE triangle row is +3.5 dB, D140). Defaults unchanged.
- **Why:** The words are VERIFIED; the fitted rows were tuned with the low level, so a default flip needs the row fixes together (D22).
- **Alternatives:** Flip the default (rejected: crunch regresses without the row fix). Fix the beat term in the oracle first (follow-up).
- **Impact:** `render.rs`, `render_opts.rs`, `synth/mod.rs`, spec s4 unison row, OQ22; tests `unison_gain_scales_the_analog_unison_sum_and_defaults_to_one`, `unison_weights_drop_the_voice_count_normalisation`. Default baselines drifted since D121 (`synth_sineplk` 4.73 to 7.48): follow-up.
