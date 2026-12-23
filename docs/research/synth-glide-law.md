# The glide law of PNO core 2

- **Checked:** 2026-12-23, OS v1.66.
- **Sources (local, never committed):** the DSP images and ARM image in an `lle_engine_run` directory, factory program "Cut Trough Lead" (Analog, mono, glide 2.6) in the EEPROM, `sharc-disasm` of `PNO/core2_sram.bin`, `tools/lle_glide_law.py`. Data: [data/synth-glide-law.csv](data/synth-glide-law.csv).
- **Question:** what does the DSP do with strip 0 word 55, where the ARM puts the Glide knob as `knob - 64` in the top byte ([synth-knob-laws](synth-knob-laws.md) s3)?

## Result

| Item | Finding | Tag |
|---|---|---|
| Reader | PNO core 2, pc `0x1209e0` (`--rwatch pno2:0xE0037:1`); ORG cores 1 and 2, PNO core 1 and SY do not load it | VERIFIED (run) |
| Index | `i` = top byte of the word, signed (`knob - 64`), plus the voice word at `DM(-9, I0)` (0 in these runs; not traced). `i = -64` turns glide off | VERIFIED (code); the offset is open |
| Rate table | `T(i)`, Q31 words around `0xB1259`: `T(i) = 0.005094088 / 1.03504833^i` within 4e-7 relative (`lle_glide_law.py table`) | VERIFIED |
| Step | semitones per pass `= T(i) * (0.47 + 0.03 D)`; `0.03` is the word at `0xE0034`, `0.47 = 0.5 - 0.03` | VERIFIED (code and run) |
| `D` | distance in semitones from the pitch the voice has when its target changes; the step is computed then and kept (`DM(-16, I6)` holds the target, `DM(-18, I6)` the step factor) | VERIFIED (code and run) |
| Motion | the step is added once per pass (2 frames, 21,701 per second) and clipped to what is left, so the pitch is linear in semitones | VERIFIED (run) |
| Pitch word | `DM 0xC2716` of a voice: one semitone is `2^24` | VERIFIED (run) |

The law reproduces the probed movement of five knob values, intervals of 12, 24 and 36 semitones up and down, to 0.01 semitone or better. A second note during a glide was run once (knob 33, tick 5300): the speed matched `D` = what was left to the new note (about 8.2 semitones).

Time for one note change, `D / (T(i) (0.47 + 0.03 D))` passes:

| Knob (display) | 12 semitones | 24 semitones | Engine default, 12 / 24 |
|---|---|---|---|
| 1 (0.1) | 15 ms | 21 ms | 0.1 / 0.2 ms |
| 32 (2.5) | 43 ms | 61 ms | 127 / 254 ms |
| 64 (5.0) | 131 ms | 182 ms | 508 ms / 1.02 s |
| 127 (10) | 1.15 s | 1.60 s | 2 / 4 s |

The manual says "constant rate". That holds inside one note change; a wider interval gets a higher rate and still takes longer.

## In the engine

Opt-in `--synth-glide-law` (`SynthLayer::glide_law`, `synth/fw_glide.rs`). It reads the knob back from `glide_sec`, latches the speed per voice when the target changes and keeps the engine's own rules for when a note glides (Mono, Legato). The default stays `(knob/10)^2 * 2 s` per octave.

## Implications

The default glide is two to four times slower than the DSP's in the middle of the knob.

## Follow-ups

- Default flip: the owner's decision (D22).
- The offset added to the index (`DM(-9, I0)`): find its writer (a Glide morph is a candidate).
- Which layers and voice types run this code: only an Analog layer A voice was probed.
