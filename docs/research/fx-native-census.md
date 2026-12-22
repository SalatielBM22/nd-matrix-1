# Which FX the factory programs still hear as native or ASSUMED

- **Checked:** 2026-12-22
- **Sources (local, never committed):** the factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (384 programs), `crates/nord-core/src/fx` and `engine/program_fx.rs` on `main` at `8b99be16`. Only counts are committed: [fx-usage-census.csv](data/fx-usage-census.csv).
- **Question:** which FX units and types does `fx` still render with a native approximation or an `ASSUMED` value instead of the firmware routine, and how many factory programs use each?

Reproduce the counts:

```bash
cargo run --release -p nord-tools --bin fx_usage_census -- ".reference/ns4-factory.ns4b" --out docs/research/data/fx-usage-census.csv
```

A program counts once per row when any **active** layer chain uses the feature (organ: layer A or B enabled; piano and synth: the layer enabled). Organ, piano and synth layers are present in 242, 294 and 351 programs.

## 1. Not the firmware routine, or not at the firmware's rate

Ordered by programs. "Opt-in" is a switch that already replaces the item; none of them is on by default.

| # | Item | Programs | What is native or ASSUMED | Opt-in |
|---|---|---:|---|---|
| 1 | Amp EQ (any band off neutral) | 232 | Firmware tone stack `0x1243F4`, but run once per 48 kHz frame, not per DSP frame (`F` = 43,402.34 Hz): response sits 1.106 times higher in Hz (at most 0.6 dB, [brightness-downstream-oracle](brightness-downstream-oracle.md)). Joint mid words and index interpolation ASSUMED | none |
| 2 | Organ rotary | 202 | Engine rotary speaker | `--leslie firmware` |
| 3 | Delay line and loop | 148 | Engine ring with linear interpolation; no level ratio or 16-bit storage. Waveshaper and damping words are inert in Digital mode. Mix and time laws are firmware | `delay_fb_filter` (LP 36, HP 19, BP 49, Off 61), `delay_ping_pong` (84), `delay_line` ([fx-delay-line](fx-delay-line.md)) |
| 4 | Compressor | 115 | Firmware gain computer at 48 kHz: attack and release run 1.106 times fast. `kCmpResponse` (fast, 13) is ignored | `compressor_response` for the flag, none for the rate |
| 5 | Delay feedback effects | 65 | Ensemble, Vibe, Chorus, Flam, Space: every rate, depth and time ASSUMED, no routine decoded | none |
| 6 | Delay analog mode | 46 | Engine `tanh(1.15 x)` and 80 ms slew, ASSUMED; the firmware turns on a fitted saturation, a low-pass per engine type and a time glide | `delay_analog_fw` ([fx-delay-analog](fx-delay-analog.md)) |
| 7 | Drive with the amp model off | 40 of 211 | Engine `tanh((1 + 4 d) x)` ahead of the EQ | `clean_drive` ([fx-clean-drive](fx-clean-drive.md)) |
| 8 | Spring reverb colour | up to 14 | Dark and Bright ignored on `kRvbType` 0, 1 by default | `spring_color` ([fx-reverb-spring-color](fx-reverb-spring-color.md)) |
| 9 | Drive on To Rotary | 4 | Engine `tanh`. The organ unit runs `0x125371`, synth and piano units run no drive | `to_rotary_no_drive` removes it; organ: `clean_drive` (D1174) |
| 10 | A-PAN and TREM with Master Clock | 3 | Run free at the stored rate: the clock is loaded for PUMP only | `mod1_clock` (D1170, [fx-mod-types](fx-mod-types.md) s7.3) |
| 11 | Drive on LP24 / HP24 | 2 (of 25) | Engine `tanh`, placed **before** the filter | `clean_drive` |

## 2. Firmware routine, with ASSUMED words or call pattern

| Unit and type | Programs | ASSUMED part | Opt-in |
|---|---:|---|---|
| Mod 2 CHOR, CHOR var | 48, 55 | Every layer gets the piano unit's words (synth writes doubled delay words, [fx-mod2-types](fx-mod2-types.md)); words are rescaled to 48 kHz | `chorus_ext40` (var: precision only) |
| Mod 2 VIBE, VIBE var | 14, 32 | same | none |
| Mod 2 SPIN, PHAS, PHAS var | 11, 10, 1 | same | none |
| Mod 2 FLANG, FLANG var | 5, 4 | same | none |
| Mod 2 ENS, ENS var | 2, 1 | same, plus circular tap registers (D95) | none |
| Mod 1 A-PAN, A-PAN var | 37, 17 | piano instance words | none |
| Mod 1 TREM, TREM var | 19, 1 | same, the TREM role is EMPIRICAL | none |
| Mod 1 PUMP (all with Master Clock) | 9 | clock word | `pump_clock_law` |
| Mod 1 RM var, A-WAH, A-WAH var, WAH | 3, 3, 2, 2 | 2 frames per call on every unit | `mod1_unit_calls` |
| Amp Small, Small II, Twin, Twin II, JC, JC II | 13, 4, 4, 13, 1, 3 | organ layers use the piano and synth unit words | none |
| Amp LP24, HP24 (the filter itself) | 19, 6 | no hardware clip | none |
| Reverb, all types (BOOTH to SPRING) | 351 | model-to-type map and level between captured `kRvbAmt` points (D410) | none |

No factory program turns the master compressor on.

## 3. Outside this list

- Multi-tap and piano reverb comparisons are a separate piece of work.
- The 48 kHz chain rate (`CANON_RATE_HZ`, D329) is ASSUMED and applies to every row.

## Implications

- Every Mod 1 and Mod 2 type of a loaded program runs a firmware routine. The engine models of `modulation.rs` are reached only by edits that clear the raw words.
- Rows 1 and 4 need no new routine: the verified ports only need to run at `F`, as the amp and reverb already do (D180, D410).
- Rows 7, 9 and 11 are the only places where a `tanh` stands in for a drive the chip computes.

## Follow-ups

1. Rows 1 and 4: run the Amp EQ and compressor behind the FX rate match, opt-in.
2. Rows 7 and 11: ported ([fx-clean-drive](fx-clean-drive.md)). Row 9: the organ unit's `To Rotary` drive needs the chain to know it is an organ layer.
3. Row 3: capture the delay unit's words and run `0x1206B0` whole ([fx-delay-feedback-words](fx-delay-feedback-words.md)).
