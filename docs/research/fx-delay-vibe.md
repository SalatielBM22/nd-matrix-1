# Delay feedback effect `VIBE`: three swept all-passes on the delay output

- **Checked:** 2026-12-23
- **Sources (local, never committed):** OS v1.66 ARM images in the harness with the stage install rig (`tools/fx_enable.py`), the FX core 1 flat SRAM image and boot words, the `sharc-fxlive` oracle, the in-repo VISA listing (`sharc-disasm`). Only offsets, derived words and residual levels are committed. Follows [fx-delay-feedback-effect](fx-delay-feedback-effect.md) and [fx-delay-space](fx-delay-space.md).
- **Question:** what does the feedback effect `VIBE` (`kDlyFbFxType` 4, 5) compute, and on what signal?

## 1. Structure

The delay unit installs `0x124562` as the second stage record, on a synth unit (4 frames per call) and a piano unit (2 frames per call): 21,701 calls a second on both. Once per call, per channel:

```
phase += step                              (32 bit, wraps)
p      = (phase + channel offset) * 2^-31  signed, in [-1, 1)
x      = 2 min(k p^2, 1) - 1
a      = centre + x depth gain
```

Then every frame runs three identical sections in series, `b` the damping:

```
low  = low + a band
high = in - low - b band
new  = band + a high
out  = low + high - b new
band = new
```

The output replaces the input: fully wet, no dry path.

| Word | Offset | Synth unit | Piano unit | From |
|---|---|---|---|---|
| `step` | `c[-30]` | `0x9C400` (type 4, 3.23 Hz), `0x51400` (type 5, 1.68 Hz) | same | ARM |
| channel offset (right) | `c[-28]` | 0 (type 4), half a cycle (type 5) | same | ARM |
| `depth` | `c[-27]` | `(70 - ceil(30 v / 127)) / 128`, `v = kDlyFbkAmt` | same | ARM, all 128 values |
| `k` | `c[-22]` | 1.5703 | same | ARM |
| `gain` | `c[-26]` | 0.0322 | 0.0625 | boot script |
| `centre` | `c[-25]` | 0.0401 | 0.0781 | boot script |
| damping slope / damping | `c[-24]`, `c[-23]` | 0 / 1.5073 | 0 / 1.4844 | boot script |

`tools/fx_delay_vibe.py words` checks every row on units 0 and 4: no difference. VERIFIED (run). The piano unit's sweep centre is about 540 Hz and covers about 300 to 780 Hz at `kDlyFbkAmt` 0.

## 2. Check against the oracle

`tools/fx_delay_vibe.py compare` puts the synth routine alone in the first stage record, feeds 6,000 frames of noise and compares 24,000 output frames with the model. The harness gain is measured with the sweep words at zero, where the sections are a wire.

| Type | `kDlyFbkAmt` | Residual |
|---|---|---|
| 4 | 0 / 127 | 1.1e-6 / 1.2e-6 of the signal |
| 5 | 0 / 127 | 1.3e-6 / 1.3e-6 |

## 3. The signal it processes

Both records name the delay's buffer, so the stage takes dry plus repeats: the dry note is swept too, once, outside the feedback loop. With the two records chained, a delay dry gain of 0 silences the output. VERIFIED (run). **ASSUMED** on hardware: no recording confirms it.

## 4. Port

Opt-in `FirmwareFx::delay_fb_vibe` (`--fx-delay-fb-vibe`), `fx/fw_delay_vibe.rs`: the piano unit words on every layer, the LFO stepped at 21,701 calls a second, the frequency scaled to the host rate. Its unit tests reproduce samples of the Python model at 43,402 Hz. The engine's own `VIBE` is a modulated delay on the repeats (ASSUMED). Factory use: `VIBE` 7 programs, variation 4 ([data/fx-usage-census.csv](data/fx-usage-census.csv)).

Limits: a synth unit's words put the centre about 2.6 % higher than the piano words used here; organ layers keep the engine path; the delay's feedback all-pass words are not ported.

## Implications

- The firmware `VIBE` is a phase sweep, not a modulated delay.
- **Disagreement:** [effects-and-routing](../specs/effects-and-routing.md) reads the manual as "`VIBE` stereo, variation mono". The words say type 4 moves both channels together and type 5 moves them apart. The port follows the words; the type to panel name mapping is unchanged.

## Follow-ups

1. Hardware recording: one long note with `VIBE` and with the variation, for the dry note and the stereo motion.

## Reproduce

```bash
cargo build --release -p nord-sharc
uv run --with unicorn python -I tools/fx_delay_vibe.py words target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --unit 0
uv run --with unicorn --with numpy python -I tools/fx_delay_vibe.py compare target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap
cargo test -p nord-core --lib fw_delay_vibe
```
