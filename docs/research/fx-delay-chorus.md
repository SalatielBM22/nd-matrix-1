# Delay feedback effect `CHOR`: the Mod 2 chorus on the delay output

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 ARM images in the harness with the stage install rig (`tools/fx_enable.py`), the FX core 1 flat SRAM image, the `sharc-fxlive` oracle. Only counts, addresses, levels and derived laws are committed. Follows [fx-delay-feedback-effect](fx-delay-feedback-effect.md).
- **Question:** what does the feedback effect `CHOR` (`kDlyFbFxType` 6, 7) run, on what signal, with what settings?

## 1. The routine and its words

The delay unit installs a second stage record after the delay. For types 6 and 7 it holds the Mod 2 chorus: `0x123798` and `0x1238EB`. The words the ARM writes into its context are the words of Mod 2 `CHOR` at fixed settings:

| `kDlyFbFxType` | Mod 2 type | `kFx2Rate` | `kFx2Amt`, `fb = kDlyFbkAmt` |
|---|---|---|---|
| 6 `CHOR` | 4 | 32 | `64 - ceil(32 fb / 127)`: 64 down to 32 |
| 7 `CHOR` variation | 5 | 85 | `100 - ceil(68 fb / 127)`: 100 down to 32 |

`tools/fx_delay_chorus.py words` compares the two contexts word for word:

| Unit | Type | Feedback values | Words | Differ |
|---|---|---|---|---|
| 0 (synth) | 6 | all 128 | 768 | 0 |
| 0 (synth) | 7 | all 128 | 1,792 | 0 |
| 4 (piano) | 6 | 9 (every 16th and 127) | 54 | 0 |
| 4 (piano) | 7 | 9 | 126 | 0 |

VERIFIED (run). `kDlyMix` changes none of these words. The organ unit 3 installs no chorus record.

## 2. The signal it processes

Both records use the input buffer `0xC0458`, and the delay routine rewrites it in place with dry plus repeats. `tools/fx_delay_chorus.py wiring` runs the two records on the live oracle with a 200 frame burst (synth unit 0, `kDlyMix` 64):

| Case | Output ends at frame | Peak |
|---|---|---|
| effect off | 200 | 0.09329 |
| `CHOR` | 709 | 0.08318 |
| `CHOR`, delay dry gain `c[4]` = 0 | silent | 0 |

So the chorus processes the delay output, **the dry note included**, and sees nothing that bypasses the delay. VERIFIED (run). Its output goes into no delay line, so it is applied once and does not accumulate over repeats (from the wiring: the delay reads its own line and the input, and the oracle run produced no repeats to measure this on, because this harness does not set the delay memory pointers).

The wiring contradicts the engine, which runs its own chorus on the repeats inside the loop, and the reading of the manual that effects build up with each tap (ASSUMED in the spec). **ASSUMED:** that the hardware colours the dry note. One recording of a single short note with `CHOR` on would settle it.

## 3. Port

Opt-in `FirmwareFx::delay_fb_chorus` (`--fx-delay-fb-chorus`), `fx/fw_delay_chorus.rs`: the ported Mod 2 chorus runs on the delay output with the settings of s1, one call per 2 frames ([fx-mod-call-rate](fx-mod-call-rate.md)), and the engine's effect on the repeats is skipped. Factory use: `CHOR` 14 programs, `CHOR` variation 7 ([data/fx-usage-census.csv](data/fx-usage-census.csv)). Off by default, `render_hash` unchanged.

Limits:

- The engine clamps the delay feedback to 0.95, so `kDlyFbkAmt` 121..127 use the amount of 121 (33 and 35 in place of 32).
- The words are those of the Mod 2 port, which uses the piano unit layout on every layer (same times, [fx-mod2-types](fx-mod2-types.md)).
- Organ layers keep the engine path.
- Not ported: the delay's feedback all-pass words `c[-0xB]`, `c[-0xA]` also change with the effect type.

## Implications

- The port follows the firmware as emulated. It should not become a default before the recording of s2.
- `ENS`, `VIBE`, `FLAM` and `SPACE` use other routines (`0x1243EF`, `0x124562`, `0x123A3E`, `0x123C0F`), none ported.

## Follow-ups

1. Hardware recording: one short note, delay mix at about 50 %, `CHOR`, then off.
2. Port the four other feedback routines; `SPACE` has the most programs (22).
3. The feedback all-pass words per effect type.

## Reproduce

```bash
cargo build --release -p nord-sharc
uv run --with unicorn python -I tools/fx_delay_chorus.py words target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --unit 0
uv run --with unicorn python -I tools/fx_delay_chorus.py wiring target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap --image target/sram/core1_sram.bin
cargo test -p nord-core --lib fw_delay_chorus
```
