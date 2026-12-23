# Delay feedback effect `FLAM`: one tap on the first channel of the delay output

- **Checked:** 2026-12-23
- **Sources (local, never committed):** OS v1.66 ARM images in the harness with the stage install rig (`tools/fx_enable.py`), the FX core 1 flat SRAM image and boot words, the `sharc-fxlive` oracle, the in-repo VISA listing (`sharc-disasm`). Only offsets, derived words and residual levels are committed. Follows [fx-delay-feedback-effect](fx-delay-feedback-effect.md).
- **Question:** what does the feedback effect `FLAM` (`kDlyFbFxType` 8, 9) compute, and on what signal?

## 1. Structure

The delay unit installs `0x123A3E` as the second stage record, on a synth unit (4 frames per call) and a piano unit (2 frames per call). Per frame:

```
line in = first  c[-23] + second c[-22]
late    = line out, D frames later
first   = late c[-21] + first  c[-25]
second  = late c[-20] + second c[-24]
```

The line holds 16-bit short floats, two frames per word. There is no feedback into it. The routine's second entry (`0x123A9E`) only clears the line.

| Word | Value | From |
|---|---|---|
| `c[-25]`, `c[-24]` (dry) | 0, 1 | boot script |
| `c[-23]`, `c[-22]` (line input) | 1, 0 | boot script |
| `c[-21]`, `c[-20]` (wet) | 1, 0 | boot script |
| `c[-32]` (tap, type 8) | `D` = 3,590 synth frames, 1,794 piano frames | boot script |
| `c[-32]` (tap, type 9) | `D` = 7,182 synth frames, 3,590 piano frames | ARM, at stage install |

So the first channel is late and nothing else changes: 41.4 ms for type 8, 82.7 ms for type 9, at the [unit rates](fx-unit-rates.md). `D = 2 (-c[-32] - 1)`. `kDlyFbkAmt` and `kDlyMix` change none of the words. `tools/fx_delay_flam.py words` checks every row on units 0 and 4. VERIFIED (run).

The ARM writes the state words when it installs the stage. A type change while the delay is on only starts the stage fade, which the harness does not complete, so each type is read from its own install.

## 2. The names say half

The UI strings call the types `Flam 20 ms` and `Flam 40 ms`, and the manual says the right channel is offset. The words give twice those times, on the first channel. The word counts of the taps (1,796 and 3,592 on a synth unit) would be 20.7 and 41.4 ms if a word held one frame, but the routine unpacks two frames from each, and the oracle plays 41.4 and 82.7 ms. Either the firmware really plays twice the named time, or the harness model of this routine or of the unit rate is wrong. **One hardware recording decides it** (OQ92).

The harness feeds the first channel from the first WAV channel. That this is the left one is ASSUMED.

## 3. Check against the oracle

`tools/fx_delay_flam.py compare` puts the synth routine alone in the first stage record, feeds 6,000 frames of noise and compares 30,000 output frames with the model. The untouched channel gives the harness gain.

| Type | Residual, delayed channel | Other channel |
|---|---|---|
| 8 | 1.6e-7 of the signal | 8.0e-8 |
| 9 | 1.6e-7 | 8.0e-8 |

## 4. The signal it processes

Both records name the delay's buffer, so the stage takes dry plus repeats: the **dry note** is late on one channel too, once, outside the feedback loop. With the two records chained, a delay dry gain of 0 silences the output. VERIFIED (run). **ASSUMED** on hardware: no recording confirms it.

## 5. Port

Opt-in `FirmwareFx::delay_fb_flam` (`--fx-delay-fb-flam`), `fx/fw_delay_flam.rs`: a short float line on the first channel of the delay output, the delays of the layer's unit (synth or piano) scaled to the host rate. The engine's own `FLAM` offsets the right channel of the repeats by 20 ms (40 ms), inside the loop (ASSUMED). Factory use: `FLAM` 7 programs, variation 4 ([data/fx-usage-census.csv](data/fx-usage-census.csv)).

Limits: organ layers keep the engine path; the delay's feedback all-pass words are not ported.

## Implications

- The port follows the firmware as emulated. It must not become a default before the recording of OQ92, which would also test the frame packing that [fx-delay-space](fx-delay-space.md) relies on.

## Follow-ups

1. Hardware recording (OQ92): one short note, delay mix low, `FLAM` on. Measure the offset between the channels of the dry note, and which channel is late.

## Reproduce

```bash
cargo build --release -p nord-sharc
uv run --with unicorn python -I tools/fx_delay_flam.py words target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --unit 0
uv run --with unicorn --with numpy python -I tools/fx_delay_flam.py compare target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap
cargo test -p nord-core --lib fw_delay_flam
```
