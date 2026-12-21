# PUMP duck rate at several tempos: the PNO word law in the SHARC oracle against the native `--pump-clock-law`

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 FX image (`target/FX/core1_sram.bin`), `sharc-fxlive --script` (new, per-pass messages), `fx_live_native mod1 --bpm --beats --pump-clock-law`, `fx_live_install 1 10`, `tools/fx_pump_clock_oracle.py`. Builds on [pump-clock-writer](pump-clock-writer.md) (D316), [oq36-pno-fx-transfer](oq36-pno-fx-transfer.md) (D353), [pump-dsp-source](pump-dsp-source.md) s3. Numbers only.
- **Question:** does the PUMP of the FX chip, driven by the PNO accumulator law (`word += R1 >> 8` per PNO pass, `R1 = round(bpm * 2^40 / (960 F))`), duck at `bpm / 60 * N / 32` Hz at several tempos, and does the native stage with `--pump-clock-law` agree?

## 1. Method

The PUMP routine (`0x122D2C`) is installed in stage 0 of the FX core 1 dispatcher with the context of the port (`fx_live_install 1 10 73 64`). Master Clock mode is the ARM's pair of context words: `c[-29]` = the address of the clock word (here a spare context word instead of `0xC0C70`), `c[-28]` = `N`. A message before every pass writes the word `p * 2 * (R1 >> 8)` (the FX pass is 4 frames, the PNO pass 2 frames, so the word advances twice per FX pass; D353: the transfer is a straight copy). The input is a steady 440 Hz sine; the duck rate is the strongest spectral component of the 1 to 12 Hz output envelope (zero padded FFT, parabolic peak, 8 s). Native: `fx_live_native mod1 --ty 10 --bpm B --beats 32/N --pump-clock-law`.

## 2. Result (VERIFIED, `tools/fx_pump_clock_oracle.py`, 8 s)

| BPM | N | expected Hz (`bpm/60 * N/32`) | oracle Hz | native Hz | oracle err % | native err % |
|---|---|---|---|---|---|---|
| 60 | 32 | 1.0000 | 0.9998 | 0.9998 | -0.018 | -0.018 |
| 90 | 32 | 1.5000 | 1.4999 | 1.4999 | -0.005 | -0.004 |
| 126 | 32 | 2.1000 | 2.1000 | 2.1000 | -0.002 | -0.002 |
| 150 | 32 | 2.5000 | 2.5000 | 2.5000 | -0.001 | -0.001 |
| 200 | 32 | 3.3333 | 3.3333 | 3.3333 | 0.000 | 0.000 |
| 126 | 16 | 1.0500 | 1.0500 | 1.0499 | -0.005 | -0.005 |
| 126 | 8 | 0.5250 | 0.5250 | 0.5250 | -0.006 | -0.006 |

The errors are the resolution of an 8 s measurement (one period at 1 Hz is 12 % of the window). Reconciliation of the figures: the formula gives 2.1000 Hz at 126 BPM, `N` = 32 (oracle 2.1000, native 2.1000). The hardware clip measures 2.098 Hz (the "2.10 / 2.11 Hz" quoted elsewhere are roundings of the clip and of this formula; the clip's own error is about 0.1 %). The 6.11 Hz free run (rate 73) is a different mode: `c[-29]` points at the routine's own phase word with `N` = 1, so it does not depend on the tempo and is not measured here ([arm-tick-timers](arm-tick-timers.md) s4).

The "formula only" cells of [pump-dsp-source](pump-dsp-source.md) s3 are now oracle output.

## 3. Native wiring (already in D316, pinned here)

`--pump-clock-law` (`FirmwareFx::pump_clock_law`): the chain owns the PNO accumulator, steps it on every frame at the tempo passed to `process_frame_with_bpm`, and the PUMP stage reads it with `N = 32 / beats` (`fw_pump_clock`). A runtime tempo edit changes only the slope: the accumulator is never written by the ARM, the position is not reset (the ARM resend of `R1` on a panel tempo edit is the open item below; if the firmware resent `R1` the model is unchanged). Tests: `tests_fw_pump_sync::the_law_clock_advances_bpm_over_sixty_beats_per_second_at_the_oracle_tempos` (the five oracle figures) and `a_tempo_edit_changes_the_slope_of_the_law_clock_and_does_not_jump_it`.

## Implications

- OQ36: the rate at several tempos is answered by the oracle (the formula is what the firmware computes); the writer, span and zero point stay as in D316 / D353.
- The default (zero at the sync switch) and the law differ only in phase.

## Follow-ups

1. Panel tempo edit on the ARM: does the store `0xC023D7B4` run again, and does it ever write `DM(0xB0164)`? Needs the ARM harness with a tempo parameter edit (`tools/arm_pump_clock.py capture` plus a SysEx / panel message): **not run here**. Local command: `uv run --with unicorn --with capstone python tools/arm_pump_clock.py capture <program.ns4p>` after a tempo edit message.
2. Second accumulator `DM(0xB0168 / 0xB016F)` and entries `0xB0166`, `0xB016A` (OQ39).
3. `NS4_LLE_BOOT_POOLS=1` run to confirm D312 leaves the word alone.

## Reproduce

```bash
cargo build --release -p nord-sharc -p nord-tools
uv run python -I tools/fx_pump_clock_oracle.py --image <FX>/core1_sram.bin --n 32 --seconds 8
uv run python -I tools/fx_pump_clock_oracle.py --image <FX>/core1_sram.bin --n 16 8 --bpm 126 --seconds 8
```
