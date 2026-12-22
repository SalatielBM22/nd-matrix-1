# The same signal through the oracle and native FX chains

- **Checked:** 2026-12-22 (branch from `main` at `7ae089b7`; tables identical to the run at `cad33ed4`), OS v1.66, release build.
- **Sources (local, never committed):** the oracle renders of [native-vs-lle-full-sound](native-vs-lle-full-sound.md); `fx_same_input`, `tools/lle_fx_same_input.py`. Data (numbers and program names only, D20, D128): [fx-same-input.csv](data/fx-same-input.csv) (default, clean drive on since D1208), [fx-same-input-tanh-drive.csv](data/fx-same-input-tanh-drive.csv) (`--fx-on no_clean_drive`, the default before it).
- **Question:** given an identical input, where do the native effects differ from the firmware's?

Every number is **EMPIRICAL**.

## 1. Method

| Item | Value |
|---|---|
| Input | the oracle's effects-off audio of a program |
| Native side | that program's rack and mix (`Stage4Engine::render_layer_input`), after 1 s of silence |
| Compared with | the oracle's effects-on audio of the same program |
| Programs | those with one sounding source and effects (156 with a sounding oracle) |
| Level into the rack | oracle level plus 10.55 dB (piano 8.5 dB), the census medians (**ASSUMED**), over the measured gain of the dry rack and mix |
| Limits | level 3 dB, colour 4 dB, tail 10 dB, width 10 dB (as in the census) |

This removes the source differences. It does not remove the oracle's limits: the piano tap, and the level assumption for units that clip or compress.

## 2. Default chain

Run on `main` with the delay feedback filter on by default (D1152).

| Engine | Programs | Within limits | Level dB | Colour dB | Tail dB | Width dB |
|---|---:|---:|---:|---:|---:|---:|
| all | 156 | 95 | 0.0 | 2.0 | -0.3 | -0.3 |
| organ | 23 | 16 | 0.1 | 1.6 | -0.3 | -0.2 |
| sample | 22 | 17 | 0.0 | 0.9 | -0.6 | -0.4 |
| piano | 62 | 29 | -0.9 | 3.5 | -0.3 | -0.2 |
| synth | 49 | 33 | -0.1 | 1.7 | -0.1 | -0.9 |

Median gaps. Most programs match; the large ones are listed below. With the `tanh` drive of before D1208: 94 within limits.

## 3. Which unit

Each outlier of the `tanh` drive chain rendered with one effect kind at a time (`--split`).

| Program | Unit | Gap dB | Note |
|---|---|---|---|
| Scream Lead AT | amp | level +15.3 | amp off, drive |
| Burning Lead | amp | level +12.9, colour 11.7 | amp off, drive |
| Windhoek B3 II | amp | colour 21.9, level +3.9 | organ, amp off, drive |
| Jazz Guitar II | amp | colour 25.0, level +6.1 | Twin, drive 0 |
| Texas Nights J3 | amp | colour 17.8 | JC II |
| B3 70s Rock | amp | colour 8.1 | Twin II |
| Time Warp Saw | mod 2 | level -5.7 | open |

## 4. Switches, against the `tanh` drive chain

Measured before D1152 made `delay_fb_filter` a default.

| Switch | Programs changed | Better | Worse |
|---|---:|---:|---:|
| `clean_drive` (before D1198) | 18 | 6 | 3 |
| `delay_line` | 36 | 2 | 1 |
| `delay_fb_filter` | 34 | 3 | 1 |
| `compressor_first` | 26 | 3 | 7 |
| `delay_ping_pong` | 20 | 2 | 5 |
| `eq_comp_rate` | 130 | 5 | 2 |
| `compressor_response`, `chorus_ext40` | 3, 1 | 0 | 0 |
| `mod1_unit_calls`, `pump_clock_law`, `delay_swing`, `to_rotary_no_drive`, `mod1_rate_morph` | 0 | 0 | 0 |

Better or worse: the summed excess over the limits moves by more than 0.1.

## 5. The clean drive's input scale

| Program | `tanh` drive | `clean_drive`, scale 1 | `clean_drive`, scale 0.5 |
|---|---:|---:|---:|
| Scream Lead AT | +14.4 | -4.5 | -0.5 |
| Burning Lead | +13.1 | -6.1 | -0.2 |
| Windhoek B3 II | +5.1 | -6.8 | -1.7 |
| Dramatic Opening | +3.0 | -3.0 | +0.3 |
| Time Warp Saw | -11.3 | -15.4 | -15.4 (mod 2 and others) |

Level gap, dB, measured before D1152. D1198 takes 0.5.

## Implications

- The FX chain is mostly faithful; the census' effect shares were largely the sources' doing.
- The drive with the amp off was the largest fault. The clean drive closes most of it and is on by default (D1208).
- The `Twin` and `JC` voicings are still approximations (bean `ns4-4p0s`): they need the firmware cabinet, not a switch.

## Follow-ups

- Measure the scale at the Amp input with a tap, instead of the fit.
- `Time Warp Saw` mod 2, -5.7 dB.
- Programs with several sources are not covered.
