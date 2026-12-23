# Unison on the firmware stage waves

- **Checked:** 2026-12-23, OS v1.66.
- **Sources:** the committed numbers [data/synth-p-words.csv](data/synth-p-words.csv) (ARM apply function run, [synth-p-writer](synth-p-writer.md)) and the LLE captures of [wave-lle-p-words](wave-lle-p-words.md). No new firmware run; `program_sweep` over the local factory bank for the effect.
- **Question:** what does `kOscUnison` do on the ANALOG waves the engine plays with a firmware stage (audit G02: 95 programs where the knob does nothing)?

## Result

| Item | Finding | Tag |
|---|---|---|
| Words | Unison reaches the P block as `a` (lane weights and `P[16]`) and `b` (lane and second-oscillator detune) | VERIFIED (ARM run, synth-p-writer s4) |
| `a = b = Unison` | the saw type rows with this mapping equal the LLE words at Unison 0..3, ratios, weights and gain (`the_saw_mix_equals_the_words_the_lle_holds`); SUPER at Unison 3 holds the `a = 3` weights in the LLE | VERIFIED for those captures; ASSUMED for the other stage types |
| Noise stages (types 46 to 48) | The four lane states share one noise seed, so Unison is mono and about 2.3 dB louder | ASSUMED, open |
| Single-oscillator stages | Unison 1: two lanes 2 cents apart, mixed by `cos, sin(pi / 8)`. Unison 2, 3: a second oscillator pair, `P[16]` down 3 dB | VERIFIED words |
| MULTI, SUPER | the same rows enter the existing word-fed stages | VERIFIED words |

## In the engine

Opt-in `--synth-stage-unison` (`synth/p_unison.rs`): up to four stage states per voice (two oscillators, two lanes), lane x left and lane y right. Default unchanged (same `render_hash`).

Factory bank, every fourth program (96): 22 change, level `-2.0 .. +0.8` dB (mean `-0.06`), no NaN, Inf or clipping.

## Not covered

- No LLE tap of a single-oscillator stage with Unison above 0, and no hardware recording: the lane-to-output routing is the reading of the WAVE stage (`fw_wave.rs`), not traced per stage.
- Start phases of the added lanes and oscillators are the engine's unison phases (ASSUMED; free running in the DSP).
- SAMPLES and FM layers (audit G04) and the waves without a stage (they keep the VA unison) are unchanged.
