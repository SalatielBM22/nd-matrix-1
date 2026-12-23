# Delay feedback filter, ping-pong matrix and compressor response words

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 update (`bank0_CODE.bin`, `bank0_SRAM.bin`, FX core 2 flat SRAM), the `unicorn` ARM harness (`tools/fx_clients.py`), the `sharc-fx` oracle, the factory bank `.ns4b`. Only derived numbers are committed. Builds on [fx-contexts](fx-contexts.md), [synth-knob-laws](synth-knob-laws.md) s2, [fx-routine-models](fx-routine-models.md) s3, [fx-compressor-row](fx-compressor-row.md).
- **Question:** what do `kDlyFbkFilt`, `kDlyFbkPingPong` and `kCmpResponse` write, and can the native chain run it?

## 1. Short answer

| Id | What the ARM writes | Tag |
|---|---|---|
| `kDlyFbkPingPong` | the delay's send matrix (s2) | VERIFIED |
| `kDlyFbkFilt` | the pole words `a1`, `a2` of the two all-passes of `0x1206B0`, a function of the filter value and `kDlyFbkAmt` (s3) | VERIFIED |
| `kCmpResponse` | the attack and release words of the compressor row (s4), wired opt-in by D362; this note adds the ARM check on three unit kinds and an oracle null | VERIFIED |

## 2. Ping-pong matrix (`c[-0x1B ..= -0x15]`)

| Word | off | on |
|---|---|---|
| `g_in` | `send` | 0 |
| `ll`, `rr` | `fb` | 0 |
| `xl` | 0 | `send / 2` |
| `xr` | 0 | 0 |
| `rl` (previous right tap to left line) | 0 | `fb` |
| `lr` (previous left tap to right line) | 0 | **1** |

`send = min(1, (kDlyMix / 64)^2)`, `fb = kDlyFbkAmt / 127`. Checked on a synth and a piano unit at five (`kDlyMix`, `kDlyFbkAmt`) settings in both states, 0 differences. The engine's ping-pong scaled **both** crossings by the feedback; the firmware crosses left to right at unity.

## 3. Feedback filter words

The routine runs the sends (input and repeats) through `HP(a1)` then `LP(-a2)`, each a first-order all-pass with gain `(1 + a) / 2`, before writing the line. Each word is linear in `kDlyFbkAmt / 127` between the bilinear poles `p(f) = (1 - tan(pi f / F)) / (1 + tan(pi f / F))` of two corners (`a1 = p(f_hp)`, `a2 = -p(f_lp)`):

| `kDlyFbkFilt` | high-pass Hz at fb 0 .. 127 | low-pass Hz |
|---|---|---|
| 0 Bypass | 5 | 7500 |
| 1 Low-pass | 5 | 750 .. 1000 |
| 2 High-pass | 87.5 .. 62.5 | 7500 |
| 3 Band-pass | 87.5 .. 50 | 750 .. 1000 |

"Bypass" still filters. The words fit these corners at 43,402.34 Hz on a synth unit and at half that on piano and organ units, within 2 ulp on all 128 `kDlyFbkAmt` values of all four modes. **The units run at twice those rates** ([fx-unit-rates](fx-unit-rates.md)), so the firmware's corners are twice the table above: the default filter keeps the table, `--fx-delay-fb-rate` doubles it. `kDlyMix` does not move the words.

Open observation (2026-12-22, same command): on the organ unit the send matrix does not change with `kDlyFbkPingPong` on (5 of 10 settings differ from the table above: it stays straight). Whether the organ delay has no ping-pong or the capture misses its write is not known; the engine applies ping-pong on every unit.

## 4. Compressor response

| `kCmpResponse` | attack pair `c[-0x20], c[-0x1F]` | release pair `c[-0x1E], c[-0x1D]` |
|---|---|---|
| 0 | `0x3DD10AC8` (0.102071), 1.0 | `0x39F18800` (4.61e-4), 0.04 |
| 1 | `0x3CBA9680` (0.022777), 1.0 | `0x3B16D300` (0.002301), 0.04 |

Same on synth, piano and organ units. The second element's attack is 1.0 and leads the linked reduction on the way up, so the audible difference is mostly the release (5 times faster at 1). The engine's `comp_fast` program bit is read as `kCmpResponse = 1` (ASSUMED).

## 5. Wiring and null tests

| Switch (all opt-in) | CLI | Native code | Null against the oracle (relative to peak) |
|---|---|---|---|
| `FirmwareFx::delay_ping_pong` (D486) | `--fx-delay-ping-pong` | `fw_delay_fb::SendMatrix` | sends of 16 calls with random frames and taps: **7.7e-8** |
| `FirmwareFx::delay_fb_filter` (D485) | `--fx-delay-fb-filter` | `fw_delay_fb::FeedbackFilter` | all-pass states of 16 calls, Band-pass at fb 100: **3.8e-7** |
| `FirmwareFx::compressor_response` (D362) | `--fx-compressor-response` | `fw_params::set_compressor_response` | 160 blocks, row words, `kCmpAmt` 100: **1.9e-6** (response 0 against it: 0.13) |

`FwDelay` now uses the same two kernels, and its golden vectors still pass. Inside `LayerFxChain` the delay with both switches equals a reference loop built from the kernels (`tests_wired_words_chain.rs`). The default chain is bit identical to before (`tests_wired_words_default.rs`; `render_hash` `3e2d1bba...` before and after).

On an Analog delay with the matrix, the engine's saturation drive of 1.15 is applied only to the feedback-scaled pass (ASSUMED); on both passes the small-signal round trip would be `1.15^2 fb` and grow from `fb` 0.76.

Not covered: the engine delay is not the whole routine (no waveshaper, level ratio, damping filter or packed 16-bit line, so it is not null against `0x1206B0` end to end); the corners are evaluated at the engine rate (ASSUMED that the engine chain should keep Hz, as the other ports do); no hardware clip.

## 6. Ported routines and their connection

| Routine (port) | Connected in the native chain | Measured error (existing oracle tests) |
|---|---|---|
| Compressor `0x120630` (`FwCompressor`) | yes, default (`compressor`, `compressor_row`); response words opt-in (D362) | 2.1e-7; chain null -102 to -108 dB ([fx-compressor-row](fx-compressor-row.md)) |
| Delay `0x1206B0` (`FwDelay`) | **no** as a whole routine; matrix and feedback all-passes opt-in (this note) | below 1e-6 ([fx-routine-models](fx-routine-models.md)) |
| Delay mix, feedback, time laws | yes, default | words exact ([fx-contexts](fx-contexts.md), [fx-delay-time](fx-delay-time.md)) |
| Amp drive `0x1228CF` (`FwAmpDrive`) and cabinet `0x122A1D` | yes, default (`amp`) | 1.4e-6 and 1.7e-4 of peak; chain 9.0e-4 |
| Amp EQ tone stack `0x1243F4` (`FwToneStack2`) | yes, default (`eq`) | bit exact model; joint mid words ASSUMED ([fx-eq-words](fx-eq-words.md)) |
| 4-frame tone stack `0x124497` (`FwToneStack4`) | **no**: the organ unit's words and routine layout are not captured | golden vectors only |
| LP24 / HP24 (`FwLp24`) | yes, default (`lp24`) | oracle golden |
| Phaser rate: TREM `0x122C39`, PHAS `0x12379B` / `0x1238FC`, FLANG, CHOR, VIBE, ENS, SPIN | yes, default (`mod1`, `mod2`); CHOR 40-bit opt-in | [fx-mod2-types](fx-mod2-types.md), [fx-mod-types](fx-mod-types.md) |
| A-PAN, RM, A-WAH, WAH, PUMP | yes, default (`mod1`, `pump`); unit call counts and PUMP clock law opt-in | oracle verified |
| Reverbs (`FwReverb`, `FwReverbMulti`) | yes, default (`reverb`) | bit exact (40-bit path) |
| Leslie `0x1256AD` (`FwLeslieE40`) | opt-in `--leslie firmware` (organ path) | word for word |
| Master 4-section IIR | wired in `MasterBus` (`master_iir_enabled`), no engine or CLI switch; position ASSUMED | `tests_master_golden.rs` |
| Master compressor | `MasterBus::set_fw_compressor`, no engine switch | as the compressor |
| ENS / CHOR as **delay** feedback effects | **no**: the delay unit's instance words are not captured; the engine models stay | routines verified as Mod 2 |

## 7. Default flip proposals (factory bank)

`program_sweep` over all 384 factory programs, 96,000 frames each with the tool's default notes and velocity, one run without and one with each switch. The default and `firmware` modes of the sweep gave the same numbers. RMS and peak are whole-render changes against the baseline.

| Switch | Programs with the feature | Renders changed | \|RMS change\| median / p90 / max | Over 0.5 / 1 dB | Max peak change | New clipping / NaN / silence |
|---|---|---|---|---|---|---|
| `--fx-compressor-response` (D362) | 14 with a fast compressor | 11 | 0.80 / 1.16 / 1.19 dB | 8 / 2 | 0.57 dB | 0 / 0 / 0 |
| `--fx-delay-fb-filter` (D485) | 163 with a delay | 144 | 0.02 / 0.15 / 1.94 dB | 6 / 3 | 2.35 dB | 0 / 0 / 0 |
| `--fx-delay-ping-pong` (D486) | 97 with a ping-pong delay | 80 | 0.10 / 0.85 / 2.84 dB | 17 / 7 | 3.65 dB | 1 / 0 / 0 |

No program outside the feature's group changed. Ping-pong is `delay_mode & 1`; the program JSON field named `delay_ping_pong` holds a filter bit.

| Switch | Proposal for the owner | Check before flipping |
|---|---|---|
| Compressor response | flip | `comp_fast` = response 1 is ASSUMED |
| Delay feedback filter | flip | the engine delay is not the whole routine (s5) |
| Ping-pong matrix | flip | `Synth Clarinet` (Bank F) newly clips 338 samples: with `kDlyFbkAmt` 0 the unity crossing adds a full-level right repeat that the engine did not have |

## Implications

- Flip proposals are in s7; none is flipped here (D362, D485, D486).

## Follow-ups

1. Capture the delay unit's remaining words (waveshaper, damping `b0 b1 a`, ring offsets) and run `0x1206B0` whole.
2. Delay feedback effects (ENS, CHOR) with the delay unit's instance words.
3. Organ unit tone routines and `FwToneStack4` words.
4. A hardware clip of a ping-pong delay with a feedback filter, and of a fast compressor.

## Reproduce

```bash
python tools/nord_os_urls.py 1.66   # then unpack as in AGENTS.md
python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/DSP
python tools/ns4_dsp_ldr.py target/DSP/dsp_image_0_FX.bin --sram target/sram
uv run --with unicorn python tools/fx_delay_fb_words.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap
cargo build --release -p nord-sharc --bin sharc-fx
python tools/fx_wired_words_golden.py target/sram/core2_sram.bin > crates/nord-core/src/fx/tests_wired_words_golden.rs
cargo test -p nord-core --lib wired -- --nocapture
```
