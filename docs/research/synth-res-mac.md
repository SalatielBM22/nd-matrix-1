# Synth resonance smoother: the decoded multiply-accumulate

Checked: 2026-12-17
Sources: ORG core 2 SRAM image of OS v1.66 (`tools/ns4_dsp_ldr.py`, listing with `sharc-disasm`, local only, nothing committed), ORG core 2 LLE (`sharc-org`), [synth-res-smoother](synth-res-smoother.md), [synth-stage-equations](synth-stage-equations.md) s4, D317.
Question: D317 left the pass smoother EMPIRICAL (the sum of products "formed exactly and truncated once", 1.9e-6 index off). What does the firmware code compute, and does the native port equal the oracle bit for bit?

## 1. Result

| # | Finding | Tag |
|---|---|---|
| 1 | The code at `0x1260BC` (byte offset `0x24C178` of `core2_sram.bin`) is `I2 = 0xE0008`, `I3 = 0xE0008`, `I4 = 0xE02EE`, `R12 = 0x3F7EB852` (0.995), `R14 = 0x3BA3D70A` (0.005f32), then per strip a software-pipelined run of `R0 = DM(I2)`, `R1 = DM(I4), F0 = F0 * F12`, `F1 = F1 * F14`, `F0 = F0 + F1`, `DM(I3) = R0`: three words per strip (8, 9, 10) against the common words 6, 7, 8, strip stride `M4 = 0x36`, partner stride `M5 = 8` | VERIFIED (listing) |
| 2 | The resonance word is strip **word 9** (`DM(0xE0009)`, the pair with common word 7 = `kFltRes`), not word 10 as D317 and the older notes wrote. Word 9 changes every pass during a knob step; 0xE0009 is read by `sharc-org` as `w9` | VERIFIED (run) |
| 3 | Arithmetic: the ALU/multiplier results stay in the 40-bit registers (32-bit significand, round to nearest even); the store `DM(I3) = R0` drops the low byte, i.e. truncates the 40-bit value toward zero to float32: `w9 <- trunc32(rn32(rn32(w9 * P) + rn32(c * G)))`. Bit equal to the oracle on all 1800 passes of the three knob steps (word 9 and `W28`) | VERIFIED (`tools/synth_filter_links.py res-step`, `native_smoother_equals_the_oracle_step_traces`), max err 0 |
| 4 | `W28 = DM(0xC2926)` = `round_half_even(rn32(w9 + 0.5) * 2^31)`, i.e. `FIX((w9 + 0.5) * 0.5 * 2^32)`; position `W28 / 2^24 = 64 + 128 w9`. The `0.5` factor is the idle LFO (ASSUMED value, unchanged) | VERIFIED (run, 1800 passes, 0 mismatches); LFO factor ASSUMED |
| 5 | Why the old forms missed: float32 round to nearest per op leaves the 24-bit significand between ops (1 pass in 2 differs); "sum exact, truncate once" skips the 32-bit register rounding and the half-even `FIX`; it differed from the oracle on some passes in scratch fits (not committed, rate not recorded) | EMPIRICAL (scratch fits); the float32 form is covered by test `plain_float_rounding_misses_half_of_the_oracle_words` |
| 6 | Saturation: none observed in the three knob-step traces (positions 47 to 81). The clip stages around `0x126926..` were not decoded | ASSUMED (the `0..127.999` clamp in `position` is kept) |

## 2. Method

```
cargo build --release -p nord-sharc
uv run python tools/ns4_dsp_ldr.py target/DSP/dsp_image_2_ORG.bin --sram DIR
target/release/sharc-disasm DIR/core2_sram.bin 0x24C178 0x24C39A      # smoother (byte offset = 2 * address)
target/release/sharc-disasm DIR/core2_sram.bin 0x24D24C 0x24D2E0      # W28 path
NS4_SHARC_ORG=target/release/sharc-org NS4_ORG_IMAGE=DIR/core2_sram.bin \
    uv run python tools/synth_filter_links.py res-step --csv docs/research/data/synth-res-step.csv
```

`res-step` now also reads `DM(0xE0009)` after every pass and compares both words with `step_model_words` (exact `Fraction` arithmetic); the CSV gains `oracle_w9`, `model_w9`. The Rust test replays the three cases with `ResonanceSmoother` and compares `W28` and the float bits of `w9`.

## Implications

- `ResonanceSmoother::pass` is the decoded MAC (40-bit register rounding, truncating store); `position` is the decoded `W28` law. The residual 1.9e-6 index of D317 is gone (0 words).
- The constants `RES_SMOOTH_POLE`, `RES_SMOOTH_GAIN` are VERIFIED with a listing address; the pass period (2 frames) and the idle LFO factor stay ASSUMED.
- The listing is not committed (D20, D128); the golden CSV holds oracle output words only.

## Follow-ups

- Confirm the pass = 2 frames period on the stage output (corner sweep at fixed `R`).
- Default decision after a listening A/B of fast resonance sweeps (owner).
- Other strip words that share the loop (8, 10 against common 6, 8) are smoothed by the same MAC; their targets are not ported.
