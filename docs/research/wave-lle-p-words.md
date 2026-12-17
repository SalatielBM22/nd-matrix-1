# P-block words of the WAVETABLE and SUPER 2..4 stages read from the LLE (PNO core 2), and the native WAVE stage against them

- **Checked:** 2026-12-16 (origin/main `546d047a3`)
- **Sources (local, never committed):** `Update Nord Stage 4 OS v1.66.exe`, `target/fw_unpacked`, `target/PNO/core2_sram.bin`, factory bank programs; `tools/arm_dsp_live.py --log` (live ARM + SHARC) for the 10 programs of [wavetable-window-scale](wavetable-window-scale.md) minus `Silent Upright`; new `tools/wave_lle_words.py`. No firmware bytes or audio are committed; the CSV holds float words of the oscillator program only.
- **Question:** the P-block words of stage `0x1247B6` (WAVETABLE) and SUPER 2..4 were `ASSUMED` (`1, 1` / `0.5, 0.5`, D303, D307 s2). What does the LLE hold in PNO core 2 after each program loads, and does the native stage match the stage record?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Finding | Evidence | Tag |
|---|---|---|
| The words are written per layer by the ARM unison writer: layer A / B / C use slots 0 / 2 / 4 (`P = 0xC169A + 0x96 slot`), odd slots keep the boot words. The words follow the layer's **Unison** value, not the oscillator wave | `tools/wave_lle_words.py` on the `PNO2.script` of 14 layers of 10 programs; the lane x words of the WAVETABLE layers are inline in `fw_wave_words` tests (no data file: `check_fw_derived.py` bars new `p-words` files, D128) | VERIFIED (run) |
| **WAVETABLE, Unison 0** (Broken Chip x3 layers, 90s Organ, Dreamy Syn Tines, Calling Whl): ratios `1, 1, 1, 1`, **one** oscillator (weights `1, 0`, second group `0, 0`), `P[16] = 0.25`. The ASSUMED `0.5, 0.5` with no gain was wrong: it had two oscillators and no `P[16]` | `fw_wave_words::the_words_equal_the_lle_capture_of_every_wave_layer` | VERIFIED |
| **Unison 2** (Gravity Whl, Shiny Synth Keys) and **3** (70s CP Strings): oscillator 1 lane pair `2^(+-4 / 1200)` (2: 4 cents, 3: 6 cents), oscillator 2 `+-1.32` cents (2) / `+-2` cents (3), both weight groups the rotation `cos, sin(pi / 8)` = `0.92388, 0.38268`, `P[16] = 0.25 / sqrt 2 = 0.17678`. Unison 1 (ANALOG layer B of Gravity Whl, same writer): 2 cents, group 0 only, `P[16] = 0.25` | same test; `the_unison_words_follow_the_arm_writer_ladder` | VERIFIED (0, 2, 3 on WAVETABLE layers; 1 on an ANALOG layer) |
| **SUPER 2..4 with Unison 3** (Dance Lead x3 layers, Super Org Punch): the 16 unison ratios of the type table, but the groups are not the type's `0.7071`: they are `0.91269 / 0.40743`, `1 / 0` alternating, `P[0..3] = 0.81609 / 0.57706` (the `a = 3` variant of [synth-p-writer](synth-p-writer.md) s4), `P[16] = 0.125`. Scream Lead AT (Unison 0) keeps `0.70711` and `0.125`. SUPER 0 (Calling Whl layer B, Unison 3) has `P[16] = 0.0884` | extractor rows of the SUPER layers (not committed) | VERIFIED (run) |
| Native WAVE stage with these words against the stage record (`PNO2` lane 0, key 60, 540 frames from the onset): **does not match** in level or DC. Native AC rms `0.10 .. 0.33`, mean `0`; LLE AC rms `0.44 .. 1.10`, mean `+0.7 .. +1.35` (Gravity Whl mean `0.01`) | section 3 | EMPIRICAL |
| Likely cause of the remaining gap: **the table, not the words** (one pair measured). For Broken Chip (wave id 14) the table the ARM uploads to `DM(0x08030000)` is 26,920 words in the LLE (13,737 for Dreamy Syn Tines, wave id 3; 90s Organ not measured), while the registry record the native stage builds for wave id 14 has 1,780 words (90s Organ id 26: 6,341; Dreamy id 3 not measured natively: the scratch run stopped there). Wave id `!=` registry record, or the loader transforms it (OQ22); a same-wave, same-note table diff is still open | script upload vs `tables_from_file` | EMPIRICAL |

## 2. What changed in the core (opt-in `--synth-wave-bank`)

`synth/fw_wave_words.rs` holds the four Unison rows (`WAVE_WORDS`, bit patterns from the capture); `wave_bank_sample` mixes the lane x and lane y oscillators (`own` / `cross`) and scales by `P[16]`, replacing `WAVE_RATIOS` / `WAVE_WEIGHTS`. `SynthLayer::unison` selects the row. The default render and all other stages are unchanged. Level: one unison-0 oscillator now sits at `0.25` of the old stage level.

## 3. Native stage vs LLE record (scratch run, 2026-12-16)

`NS4_WAVE_TABLES=<OS v1.66 exe>`, stage at 86,804.69 Hz, `f = 261.63 Hz`, wave id = table id (as `SynthLayer::wavetable_index`); LLE from `PNO2_tap.f32` (`tools/arm_dsp_live.py --capture-tap`).

| Program (wave id, Unison) | native mean / AC rms / peak | LLE mean / AC rms / peak |
|---|---|---|
| Broken Chip (14, 0) | 0.007 / 0.213 / 0.378 | 0.762 / 0.439 / 1.427 |
| 90s Organ (26, 0) | -0.001 / 0.101 / 0.356 | 0.725 / 0.599 / 1.578 |
| Dreamy Syn Tines (3, 0) | 0.001 / 0.198 / 0.413 | 0.745 / 0.509 / 1.475 |
| Gravity Whl (12, 2) | -0.013 / 0.327 / 0.689 | 0.013 / 0.592 / 2.780 |
| Shiny Synth Keys (36, 2) | 0.021 / 0.206 / 0.533 | 1.347 / 1.101 / 2.778 |

Phases are free running in the LLE, so only statistics are compared, not words; word-for-word needs the LLE table (below).

## Implications and follow-ups

- The P block is closed for WAVETABLE (4 Unison rows) and read for SUPER 2..4 / SUPER 0; D303's "ASSUMED P-block" reason against D127 is removed, but the firmware bank still cannot be promoted: the table is wrong (OQ22).
- Follow-up 1: read the table the ARM uploads (script `0x8030000..`) for a WAVE program and diff it against `tables_from_file`; that gives the wave id to record map and the loader transform.
- Follow-up 2: the verified-words SUPER path (`StageWords::for_wave`) ignores Unison; add the `a` variants (groups above) per layer.

## Reproduce

```bash
# per program, then one CSV block per layer (slots 0 / 2 / 4)
uv run --with unicorn --with capstone python tools/arm_dsp_live.py ... --log <dir> --capture-tap --key-ticks 300
uv run python tools/wave_lle_words.py "Gravity Whl" a 2 wavetable <dir>/PNO2.script
cargo test -p nord-core --lib fw_wave_words
```
