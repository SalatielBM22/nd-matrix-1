# What the delay writes into its line: level ratio and packed storage

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 update, the FX core 1 flat SRAM image, the ARM boot log (`tools/arm_bulk_tables.py capture`), the ARM harness with the stage install rig (`tools/fx_enable.py`), the `sharc-fx` oracle. Only derived numbers are committed. Builds on [fx-routine-models](fx-routine-models.md) s3 and [fx-delay-feedback-words](fx-delay-feedback-words.md).
- **Question:** the engine delay runs the firmware send matrix, feedback all-passes and time law, but not the whole routine. Which of the rest is audible?

## 1. The words of a delay unit

Context of a synth unit (`c[0]` = DM `0xC1D0A`, FX DSP), a piano unit (`0xC1DDC`, FX DSP) and an organ unit (`0xB289A`, piano DSP core 1), image values with the ARM's boot writes over them. All three hold the same words:

| Words | Value | Effect |
|---|---|---|
| `c[5]` waveshaper mix | 0 in Digital mode (ARM write) | no shaper in Digital mode; Analog mode writes 1.0 (`kDlyMode`, not part of this stage) |
| `c[-1] c[0] c[1]` damping filter | 1, 0, 0 in Digital mode (ARM) | identity in Digital mode; Analog mode writes a low-pass |
| `c[0xB]` meter decay, `c[0xE]` ratio smoothing | `0x3F7FF2E4` (image) | used below |
| `c[0x24]`, `c[0x25]` ratio clamps | 1.5, 0.25 (ARM) | used below |

VERIFIED: `boot_log.jsonl`, the ARM's ratio clamp writes; image words read from the flat SRAM image of each DSP (`tools/ns4_dsp_ldr.py --sram`, word `address * 4`).

## 2. The level ratio

Per call (two frames), with `sends` the matrix output and `fed` the sends after the `kDlyFbkFilt` all-passes:

```
R    = clamp(max(P7), 0.01, 1) / max(P9, 0.01)
r    = clamp(R (1 - k) + r k, 0.25, 1.5)
line = fpack(fed * r)                      ; 16-bit float
P9   = max(P9 d, |fed|) ;  P7 = max(P7 d, |sends|)
```

So the firmware's feedback filter does **not** make each repeat quieter: the ratio gives the loss back, up to +3.5 dB per pass. The engine had the filter without it.

`fx/fw_delay_line.rs` is this stage. It matches the routine port `FwDelay` (oracle golden) on the ratio state (equal) and the packed line words (equal) over 6,000 calls.

## 3. Audible effect

Chain run, 48 kHz, filter Low-pass, `kDlyFbkAmt` 0.8, a 50 ms 1.5 kHz burst; energy of each repeat with the stage against without it:

| Repeat | 1 | 2 | 3 |
|---|---:|---:|---:|
| With `delay_line` | +0.6 dB | +4.2 dB | +7.6 dB |

## 4. Still not the whole routine

- **ASSUMED:** the two frame call of `0x1206B0` for every unit (synth units run `0x1208AF`, two blocks per call); the engine sample scale is the bus scale.
- The words are the same on every unit. The meters decay once per block of 2 frames and the ratio is smoothed once per call ([fx-unit-rates](fx-unit-rates.md)): the meters fall to 1/e in 0.12 s on a synth unit and 0.23 s on a piano or organ unit, the ratio in 0.23 s on all. Corrected 2026-12-22: earlier versions assumed half these sample rates.
- **Feedback effects** (`kDlyFbFxType`): the ARM installs a second stage record after the delay (`0x123798` / `0x1238EB` Chorus, the Mod 2 routines; `0x1243EF` Ensemble; `0x124562` Vibe; `0x123A3E` Flam; `0x123C0F` or `0x123ABE` Space). Both records name the same input buffer (`0xC0458` on synth unit 0). Read as a plain series chain, that would put the effect on the dry signal too, so how the DSP's stage walker routes it has to be decoded before any of them is ported. Not ported.
- The organ unit's variant `0x1208D9` reads other time words; ASSUMED: its level stage is the one above.

## Implications

- `FirmwareFx::delay_line` (`--fx-delay-line`, off by default) adds the stage. It applies to every program with the delay on (148 in the factory bank); it changes the sound most where the filter is not Off.

## Follow-ups

1. A recording of a filtered delay with high feedback would confirm the level of the repeats.
2. Decode the stage walker (`0x12128B` loop) for the feedback effects.
