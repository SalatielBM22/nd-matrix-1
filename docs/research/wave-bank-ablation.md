# Ablation of the firmware WAVE bank (D127) against the PNO core 2 voice window of the LLE

- **Checked:** 2026-12-17 (base `main` @ `b44122530`, OS v1.66, includes D317 P-block words).
- **Sources (local, never committed):** `Update Nord Stage 4 OS v1.66.exe` (the `NS4_WAVE_TABLES` image), `target/fw_unpacked/bank0_{CODE,SRAM}.bin`, `target/oled/eeprom.bin`, `target/PNO/core2_sram.bin`, `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, the 10 factory programs under `factory_programs/Program`, `ns4` and `sharc-live` built from this checkout. Tools: `tools/arm_dsp_live.py --capture-tap`, `tools/lle_band_compare.py`, new `tools/wave_bank_ablation.py` (tests: `tools/tests/test_wave_bank_ablation.py`). Background: D127, D303, D317, [treble-and-wavetable-lle](treble-and-wavetable-lle.md), [wave-lle-p-words](wave-lle-p-words.md), [wavetable-window-scale](wavetable-window-scale.md), [firmware-flag-audit](firmware-flag-audit.md) row `synth_wave_bank`. Method and format follow the `--synth-osc-env-morph` ablation (PR 926, `docs/research/synth-osc-env-morph-ablation.md` once merged).
- **Question:** against the LLE, is the native render with the firmware WAVE bank (the flip candidate) closer than with the 64-table placeholder (today's default when `NS4_WAVE_TABLES` is unset), per program and in total, and does the evidence support flipping? Nothing was flipped.

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. What is compared (and what is not)

- **Arms.** "placeholder" = `ns4 render-patch --no-synth-wave-bank`; "bank" = `--synth-wave-tables <OS v1.66 exe>` (same code path as `NS4_WAVE_TABLES`, D127, with the D317 P-block words). Key 60, velocity 100, 24,000 frames, hold 12,000.
- **Reference.** The `PNO2` voice window `0xC1F89:8:1` of the live ARM + SHARC system (the oscillator-stage record of core 2, 86,804.69 Hz), one capture per program with the same stream for both arms.
- **Metrics** (`lle_band_compare.compare_spectra`, onset aligned, resampled to 48 kHz, native slice and LLE slice start 20 ms after onset): `2-20k` = |power share difference| in 2 to 20 kHz re total, dB; `shape` = level-free third-octave mean |d|, 100 Hz to 8 kHz, dB. Both are level free because the window is pre-filter and pre-gain.
- **Reach.** 7 of the 10 programs whose ARM stream uploads a wavetable have a WAVETABLE layer. The 3 SUPER 2..4 programs (Dance Lead, Super Org Punch, Scream Lead AT) render **byte-identically** in both arms: the bank does not reach them (VERIFIED, `wav same = yes` below). Of the 384 factory programs, 13 have a Wavetable layer (D303 s5); the rest are bit-identical with the flag on or off.
- **What the LLE cannot judge:**
  1. Anything after the oscillator stage: filter, layer gain, pan, FX, level. The window is a stage record (peaks of +14 dBFS are a stage scale, [wavetable-window-scale](wavetable-window-scale.md)), so no level or loudness comparison exists, and no hardware clip of any WAVE program exists (D22).
  2. Word-for-word equality: oscillator phases are free running in the LLE; only spectra are comparable.
  3. Whether wave id maps to the registry record the native stage builds. In the LLE the table the ARM uploads for Broken Chip is 26,920 words, the native record 1,780 (OQ22, [wave-lle-p-words](wave-lle-p-words.md) s1). This is the likely reason the bank is not closer, and the window shape error cannot separate "wrong table" from "wrong words".
  4. Anything about how it sounds on a keyboard: one note, one velocity, 62 to 112 ms of signal.
  5. SUPER 2..4 layers (not reached by the flag).

## 2. Reproduce

```bash
# LLE captures (80 s each; one per program; --key-ticks 300 = 62 ms, 1500 = 112 ms of window)
M=<main checkout>   # holds target/fw_unpacked, target/PNO, target/oled, .reference, factory_programs
uv run --with unicorn --with capstone python tools/arm_dsp_live.py $M/target/fw_unpacked/bank0_CODE.bin \
  $M/target/fw_unpacked/bank0_SRAM.bin --eeprom $M/target/oled/eeprom.bin \
  --program "$M/factory_programs/Program/Bank D/Broken Chip.ns4p" --live $M/target/release/sharc-live.exe \
  --poll-advance 64 --ns4b "$M/.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --out o.json \
  --chip "PNO:2=org=$M/target/PNO/core2_sram.bin=0xC1F89:8:1" --log <taps>/BrokenChip --capture-tap --key-ticks 1500
# native arms and metrics (all 10 programs with --taps of the 300 tick set; the 7 WAVETABLE ones with 1500)
cargo +1.100.0 build --release -p nord-core --bin ns4
uv run python tools/wave_bank_ablation.py --ns4 target/release/ns4.exe \
  --tables "$M/.reference/Update Nord Stage 4 OS v1.66.exe" --programs $M/factory_programs/Program \
  --taps <taps> --work <scratch> [--only "Broken Chip" ...]
```

Determinism: a fresh 300 tick capture of Broken Chip is byte-identical to the 2026-12-16 capture of the D317 session (sha256 `ea7ffc1c...8461`, 43,392 bytes); the 300 tick set below is that earlier capture, the 1500 tick set was captured today.

## 3. Result

`2-20k` and `shape` in dB, native minus LLE (lower is closer). "bank closer" is per metric.

### 3.1 Window 1500 ticks (112 ms), the 7 WAVETABLE programs

A program is "not discriminating" when both scores differ by less than 0.1 dB between the arms (`TIE_DB`); it stays out of the mean.

| Program | placeholder 2-20k / shape | bank 2-20k / shape | bank closer (2-20k, shape) |
|---|---|---|---|
| Broken Chip | 7.9 / 13.4 | 0.8 / 8.8 | yes, yes |
| 90s Organ | 1.5 / 11.3 | 13.2 / 11.7 | no, no |
| Dreamy Syn Tines | 0.9 / 11.0 | 15.5 / 14.3 | no, no |
| Calling Whl | 63.5 / 15.7 | 63.5 / 15.7 | not discriminating (native render moves by 0.01 dB rms, see below) |
| Gravity Whl | 14.2 / 14.2 | 16.9 / 19.0 | no, no |
| Shiny Synth Keys | 15.5 / 11.5 | 2.5 / 9.9 | yes, yes |
| 70s CP Strings | 10.8 / 8.5 | 18.2 / 11.0 | no, no |
| **Mean, 6 discriminating** | **8.46 / 11.66** | **11.16 / 12.45** | **2 of 6, 2 of 6** |

### 3.2 Window 300 ticks (62 ms), all 10 programs

| Program | placeholder 2-20k / shape | bank 2-20k / shape | wav same |
|---|---|---|---|
| Broken Chip | 13.4 / 20.4 | 4.7 / 13.7 | no |
| 90s Organ | 9.4 / 13.8 | 21.1 / 11.1 | no |
| Dreamy Syn Tines | 4.1 / 18.8 | 12.3 / 15.2 | no |
| Calling Whl | silent | silent | no |
| Gravity Whl | 14.8 / 13.2 | 17.6 / 15.4 | no |
| Shiny Synth Keys | 17.5 / 20.6 | 4.5 / 18.0 | no |
| 70s CP Strings | 31.1 / 14.9 | 38.5 / 16.9 | no |
| Dance Lead (SUPER) | 9.4 / 11.2 | 9.4 / 11.2 | **yes** |
| Super Org Punch (SUPER) | 7.0 / 14.1 | 7.0 / 14.1 | **yes** |
| Scream Lead AT (SUPER) | 39.2 / 14.7 | 39.2 / 14.7 | **yes** |
| **Mean, 6 discriminating** | **15.07 / 16.94** | **16.44 / 15.05** | 2-20k closer 2 of 6, shape closer 4 of 6 |

**Direction.** It depends on the program, not on the flag:

- Closer on both metrics in both windows: **Broken Chip, Shiny Synth Keys** (2-20k 7.9 to 0.8 and 15.5 to 2.5 dB at 112 ms).
- Farther on both metrics in both windows: **Gravity Whl, 70s CP Strings**; Dreamy Syn Tines is farther on 2-20k in both and on shape at 112 ms (14.3 against 11.0) and closer on shape at 62 ms (15.2 against 18.8).
- 90s Organ: 2-20k much worse in both windows (1.5 to 13.2 dB), shape within 0.4 dB at 112 ms.
- Mean 2-20k: worse in both windows (8.46 to 11.16 dB; 15.07 to 16.44 dB). Mean shape: **changes sign with the window** (11.66 to 12.45 dB at 112 ms, 16.94 to 15.05 dB at 62 ms), so it is inside the noise of a one-note, 60 to 110 ms comparison.
- Earlier, before D317: D303 measured mean shape 10.9 (placeholder) to 12.5 dB (bank) and mean 2-20k 8.3 to 7.3 dB, on a different program set (6 sounding programs, Calling Whl excluded and Dance Lead absent) with older code. The sets differ, so this is a loose comparison only: the shape stays about 1 dB worse for the bank, and the 2-20k mean no longer improves.

## 4. Recommendation

**Flip: no.** Numbers: at the matching 112 ms window the bank is closer to the LLE on 2 of 6 programs on both metrics, the mean 2-20k difference grows from 8.46 to 11.16 dB and the mean shape error from 11.66 to 12.45 dB; at 62 ms the shape mean improves (16.94 to 15.05 dB) but the 2-20k mean still grows (15.07 to 16.44 dB). No consistent gain appears, and 4 of 6 programs (Gravity Whl, 70s CP Strings, 90s Organ, Dreamy Syn Tines) get worse in 2-20k in both windows.

Reasons not to flip beyond the numbers:

- The cause is probably the table, not the words (OQ22): the table the ARM uploads for Broken Chip is 15 times the native record. The two programs that improve may do so by luck of spectrum, not because the table is right.
- A flip of `FirmwareOptions::default()` is not possible anyway (the tables are firmware, D20, D128); the only available flip is "on when `NS4_WAVE_TABLES` is set", which is already D127. A PARITY preset including `synth_wave_bank` would change nothing without the user's image.
- It reaches 13 of 384 programs.

What would change the recommendation: the wave id to table map confirmed against the uploaded table (OQ22), after which the shape on the 7 programs should fall well below 8 dB; or a hardware clip of a WAVE program.

## 5. Implications

- Keep D127 as is (default only when `NS4_WAVE_TABLES` is set, `--no-synth-wave-bank` opts out). D303's decision stands; its "ASSUMED P-block" reason is gone (D317), the table-map reason is open.
- The window metrics do not discriminate Calling Whl: the LLE record sounds (peak 1.26, AC rms 0.26 at 1500 ticks) but the native render is almost unchanged by the bank (peak 0.2834 in both arms, rms 0.0695 against 0.0696), so the WAVE layer is not what dominates the native render at key 60 and the 63.5 dB share difference comes from other content. At 62 ms the program reads silent in both arms.

## 6. Follow-ups

- OQ22: read the table the ARM uploads for a WAVE program (`DM(0x08030000..)`) and diff it against `tables_from_file`; rerun this ablation afterwards (the command above is unchanged).
- A native stage dump of the WAVE bank (same note, pre-filter) would allow word statistics against the window (D317 s3 did one by scratch run, not committed).
- Longer captures (more than 1500 ticks) and several notes would cut the noise of the shape mean.
