# Delay feedback effect `SPACE`: four all-passes per channel on the delay output

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 ARM images in the harness with the stage install rig (`tools/fx_enable.py`), the FX core 1 flat SRAM image and boot words, the `sharc-fxlive` oracle, the in-repo VISA listing (`sharc-disasm`). Only offsets, derived gains and residual levels are committed. Follows [fx-delay-feedback-effect](fx-delay-feedback-effect.md).
- **Question:** what does the feedback effect `SPACE` (`kDlyFbFxType` 10, 11) compute, and on what signal?

## 1. Structure

The delay unit installs a second stage record after the delay: `0x123C0F` on a synth unit (4 frames per call), `0x123ABE` on a piano unit (2 frames per call). Per channel:

```
for each of 4 stages, in series:   d = line[n - D]
                                   y = d + g x
                                   line[n] = short16(x - g y)
                                   x = y
out = wet y4 + dry x_in
```

| | Value |
|---|---|
| `g` | 0.7 |
| `D` left, synth unit frames (86,804.69 Hz) | 456, 1112, 880, 688 |
| `D` right | 488, 1152, 856, 640 |
| `D` on a piano unit (43,402.34 Hz) | half of each: the same times |
| line storage | 16-bit short float (`FPACK`), two frames of one channel per word |
| type 10 `wet` / `dry` | 0.707 / 0.707 |
| type 11 `wet` / `dry` | 1.0 / 0.0 |

`kDlyFbkAmt` and `kDlyMix` change none of the words. `tools/fx_delay_space.py words` prints this table from the ARM's words for units 0 and 4. VERIFIED (run). The organ unit 3 installs no record.

The gain words are read with broadcast to both processing elements (the word after `g` is all ones, a NaN), so every frame uses the same `g`.

## 2. Check against the oracle

`tools/fx_delay_space.py compare` puts the synth routine alone in the first stage record, feeds 6,000 frames of noise and compares 30,000 output frames with the model:

| Type | Residual over 2,600 frames | Over 30,000 frames |
|---|---|---|
| 10 | 1.8e-6 of the signal | 4.6e-5 |
| 11 | 5.0e-6 | 7.3e-5 |

The residual grows as single 16-bit rounding flips recirculate. It stays below the line's own quantisation noise (about 1.4e-4). The harness applies an unknown gain before the record and one after it; only their product is measured, and the split is fitted on the first 2,600 frames. Not bit-exact for that reason.

Two harness traps: the line region of the boot state is written by other stages, so the check moves it; and a delay stage in front passes the signal at 0.999982, not 1.

## 3. The signal it processes

Both records name the buffer `0xC0458`, which the delay rewrites with dry plus repeats, so `SPACE` diffuses the **dry note too**, once, outside the feedback loop. In `compare`, with the two records chained, a delay dry gain of 0 (`c[4]`) silences the output of the all-wet type (no repeats arise in this harness): the signal it diffuses is the dry one. VERIFIED (run). **ASSUMED** on hardware: no recording confirms it.

## 4. Port

Opt-in `FirmwareFx::delay_fb_space` (`--fx-delay-fb-space`), `fx/fw_delay_space.rs`: the table of s1 on the delay output, delays scaled to the host rate, the engine's effect on the repeats skipped. The engine's own `SPACE` is two all-passes at 0.55 inside the loop (ASSUMED). Factory use: `SPACE` 10 programs, variation 12 ([data/fx-usage-census.csv](data/fx-usage-census.csv)). Off by default.

Limits: at a host rate other than 43,402 or 86,805 Hz the delays round to whole frames; organ layers keep the engine path; the delay's feedback all-pass words that change with the type are not ported.

## Implications

- The port follows the firmware as emulated. It should not become a default before one hardware recording of a short note.
- The structure is a few lines, so `FLAM`, `VIBE` and `ENS` may be as small. Their routines are `0x123A3E`, `0x124562`, `0x1243EF`.

## Follow-ups

1. Hardware recording: one short note, `SPACE` variation (all wet), so the dry note is either diffused or clean.
2. Port `FLAM`, `VIBE`, `ENS`.

## Reproduce

```bash
cargo build --release -p nord-sharc
uv run --with unicorn python -I tools/fx_delay_space.py words target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --unit 0
uv run --with unicorn python -I tools/fx_delay_space.py compare target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap
cargo test -p nord-core --lib fw_delay_space
```
