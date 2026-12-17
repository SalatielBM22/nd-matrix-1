# B3 Leslie: the 370-tap FIR0 tail in native `--leslie firmware`, and the level/presence gap that remains

- **Checked:** 2026-12-16
- **Sources (local, never committed):** `target/bulk/pno_core1.script` (boot log, OS v1.66), `C:/tmp/leslie_census/w_NN/wav` (LLE `pno1` captures of the 26-program census of [b3-leslie-fir-accel](b3-leslie-fir-accel.md)), `tools/fx_leslie_tail.py`, `ns4 render-patch`, `tools/compare_core_lle.py` conventions (mono, held `0.0875..0.2375 s`, DAC = host `x` + 6.02 dB). Numbers only: [data/b3-leslie-tail-census.csv](data/b3-leslie-tail-census.csv).
- **Question:** does adding the 370-tap tail the SHARC+ FIR0 computes (follow-up 2 of b3-leslie-fir-accel) to the native `fw_leslie*` close the +8.44 dB 2-8 kHz overshoot and the -13.23 dB level gap of `--tone-source b3wheels --leslie firmware` against the LLE `pno1` lane, over the 16 B3 programs?

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | The tail needs no new arithmetic in the port: the routine `0x1237F8` already adds `d` from the second buffer `c[-20]` at `c[-8] + c[-3]` (4 words per call, `[L0 R0 L1 R1]`) and scales the sum by 128. `LeslieTail` computes `d = sum_{lag 32..401} h x'` (`x' = 2^-7 x`, the cabinet input read back from the history ring `c[-27]` at `c[-10] + c[-5]`) for both cabinets and both lanes and writes it where the routine reads it. A tap at lag 32 changes nothing in the first 32 frames and the output afterwards; an all-zero tail is bit-identical to the plain processor | VERIFIED (`tests_fw_leslie_tail.rs`; slot layout from the generated callee, `fw_leslie_callee.rs` `0x12385B..0x12386F`) |
| 2 | The 2 x 370 coefficients are not in the loader image (all zero in `core1_sram.bin`) and not in `bank0_CODE` as `f32` words (no match for the SW taps): the ARM sends them at boot. They are therefore **not committed** (D128). `tools/fx_leslie_tail.py` writes them from the boot log into a local file; `NS4_LESLIE_TAIL=<file>` turns the tail on | VERIFIED (search of `bank0_CODE`, SRAM dump) |
| 3 | Over the 16 B3 programs, native `B3Wheels + --leslie firmware --leslie-ring advance` goes from **-13.23 to -9.10 dB** mean RMS against LLE `pno1` DAC and its 2-8 kHz share overshoot from **+8.44 to +5.18 dB** (1.5-3 kHz `+4.41`, 3-8 kHz `+4.01`). Level is closer to LLE in 13 of 16 programs (`Old Forest`, rotary off, is unchanged; `Meditation II` moves 0.2 dB). The 2-8 kHz share is closer in 10 of 16; in `Reggae`, `70s Rock`, `Praise Split`, `The Gospel II` and `Squabble` it now overshoots to too dark by 1 to 11 dB (these have the strongest LLE presence) | EMPIRICAL (16 programs, one note C4 vel 100) |
| 4 | `--firmware-all --firmware-routing --leslie firmware` with the tail is **+1.89 dB** mean RMS against LLE (was -2.49) but 2-8 kHz is `+10.3` dB, brilliance `+14.3` dB: the firmware-all voices carry presence of their own that the LLE chain does not | EMPIRICAL |
| 5 | The remaining -9.1 dB level gap of the `B3Wheels` path is the organ level `K = 2.8` that no firmware word equals ([audio-remaining](audio-remaining.md) row 3), not the tail; the native default (engine rotary) stays within `+0.52` dB mean of LLE | EMPIRICAL (census) |

## 2. What stays open

- The residual `+5.2 dB` at 2-8 kHz: the tail moves the shape the right way by 3.3 dB but not all the way, so another cabinet or amp contribution is still missing in `--leslie firmware` (candidates: the horn/drum mix words, the amp stage of the organ layer, the tone-wheel brightness of `B3Wheels`). Not isolated here.
- The tail is computed per frame (exact 402-tap convolution), not in the accelerator's blocks of 16 outputs, so the latency of the block structure (up to 16 frames) is not modelled. ASSUMED: it does not matter for level or band shares; no phase clip exists.
- (b) boot-time DSP slot counts without `FxInstallAt` and (c) a single-note B3 hardware clip were **not** done (LLE-side work and no hardware clip exists; none was invented).
- `B3Wheels` flip criterion of D225: unchanged. Against it, `B3Wheels + leslie firmware + tail` scores -9.10 dB mean level and +5.18 dB 2-8 kHz share; the flip stays the owner's call.
- Cost: 4 x 370 multiply-adds per frame (about 71 M MAC/s) when the tail is on; off by default.

## 3. Implications and follow-ups

1. Opt-in only: `NS4_LESLIE_TAIL` unset keeps every render bit identical. No default flips.
2. A runtime source for the coefficients that needs no boot capture (the ARM routine that sends them) would remove the local file.
3. Find the rest of the 2-8 kHz gap and the `K` level with the per-program table in the CSV.

## Reproduce

```powershell
uv run python tools/fx_leslie_tail.py target/bulk/pno_core1.script C:\tmp\leslie_tail.bin
$env:NS4_LESLIE_TAIL = 'C:\tmp\leslie_tail.bin'
cargo run --release -p nord-core --bin ns4 -- render-patch "factory_programs/Program/Bank A/B3 Chords n Solo.ns4p" --note 60 --velocity 100 --frames 24000 --hold 12000 --tone-source b3wheels --leslie firmware --leslie-ring advance --wav out.wav
```
