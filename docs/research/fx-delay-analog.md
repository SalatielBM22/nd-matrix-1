# Delay Analog mode (`kDlyMode`)

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 ARM images in the harness with the stage install rig (`tools/fx_enable.py`), the FX core 1 flat SRAM image. Only derived numbers are committed. Builds on [fx-routine-models](fx-routine-models.md) s3, [fx-delay-time](fx-delay-time.md) and [synth-knob-laws](synth-knob-laws.md) s2.
- **Question:** what does the firmware do differently in Analog mode? The engine used `tanh(1.15 x)` on the feedback and an 80 ms time slew, both ASSUMED.

## 1. The words the mode writes

`kDlyMode` is read as a Q16.16 cell. A capture that feeds the plain integer 1 sees Digital mode and reports no difference. Switching a delay unit to Analog writes:

| Words | Digital | Analog, synth | Analog, piano | Analog, organ |
|---|---|---|---|---|
| `c[5]` waveshaper mix | 0 | 1.0 | 1.0 | 1.0 |
| `c[-1] c[0]` damping `b0 b1` | 1, 0 | 0.152520 | 0.271128 | 0.5 |
| `c[1]` damping pole `a` | 0 | 0.694960 | 0.457742 | 0 |
| Unit frame rate | | `F` = 43,402 Hz | `F`/2 | `F`/2 |
| Cutoff at the unit's rate | none | 2.46 kHz | 2.46 kHz | 5.43 kHz |
| `c[0x19]` time pole | (crossfade) | not in the context | not in the context | 0.999693 (150 ms) |

VERIFIED (run): the unit frame rates come from the delay filter words, which fit `F` on the synth unit and `F`/2 on the organ and piano units within 2 ulp (`tools/fx_delay_fb_words.py`, [fx-delay-feedback-words](fx-delay-feedback-words.md) s3). A first version of this note converted every unit at `F`, which put the piano and organ cutoffs an octave high and halved the organ glide.

VERIFIED (run): `python tools/fx_delay_analog.py words`. The damping words do not change with `kDlyRateClkDiv`, `kDlyMix`, `kDlyFbkAmt`, `kDlyFbkFilt` or `kDlyFbkPingPong`. A mode change on a live delay also fades the stage out (`-0.005` in the stage record) before the words are posted.

## 2. The shaper law

`line = 3.56506 * P(clip(0.3 v, 0.99993))`. `P` is the 1025 entry table at `c[6]`. It is a smooth curve: a degree 7 polynomial matches every entry to 1.7e-6.

```
P(x) = 0.919995 x - 0.172017 x^2 - 0.092643 x^3 + 0.010366 x^4 + 0.011907 x^5 - 0.000015 x^6 - 0.000925 x^7
```

- VERIFIED (fitted law): `python tools/fx_delay_analog.py check core1_sram.bin`.
- Small-signal gain `0.3 * 0.92 * 3.56506 = 0.984`. The negative side is nearly linear down to `-3.3` (`P(-1) = -1`); the positive side bends (`P(1) = 0.677`). So it adds even harmonics, unlike the engine's symmetric `tanh`.

## 3. Where each piece sits in the routine

| Piece | Place | Effect |
|---|---|---|
| Shaper | on every sample written into the line, after the level ratio | accumulates with each repeat |
| Damping low-pass | on the taps to the output; the feedback sends use the raw taps | colours the wet signal once, not cumulatively |
| `kDlyFbkFilt` all-passes | on the sends, always | block the DC of the asymmetric curve |

## 4. Engine

`FirmwareFx::delay_analog_fw` (`--fx-delay-analog`, off by default) in `fx/fw_delay_analog.rs` replaces the `tanh` and the 80 ms slew when the program's delay mode is Analog. It keeps the cutoffs in Hz and the time constant in seconds at any host rate. The engine picks the cutoff from the chain's engine type.

- **ASSUMED:** the engine sample scale is the FX bus scale (sets how hard the shaper is driven); the organ time constant (150 ms) for the piano and synth units, whose time words are not in the context.
- 46 factory programs use Analog mode ([fx-native-census](fx-native-census.md)).

## Implications

- Digital mode writes identity damping (`b0 = 1`, `b1 = a = 0`), which leaves the filter state at zero, so the port clears it there.
- `check` tests the law of `tools/fx_delay_analog.py`; `test_the_rust_port_ships_the_same_law` ties the Rust constants to it.

- Corrects the reading of [fx-delay-line](fx-delay-line.md) s1: the shaper and damping words are inert only in Digital mode.
- Other captures of boolean or small-range `Edt_Effects` ids that fed plain integers may be blind in the same way ([synth-knob-laws](synth-knob-laws.md) s2).

## Follow-ups

1. Measure the FX bus scale at the delay input; it sets the saturation level.
2. Decode how the piano and synth units move the echo time in Analog mode.
