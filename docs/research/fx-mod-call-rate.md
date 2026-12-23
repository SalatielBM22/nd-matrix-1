# A-Pan, Tremolo and Mod 2 call rate: the port's LFOs run at half speed (OQ21, OQ38)

- **Checked:** 2026-12-22
- **Sources (local, never committed):** the FX Core 1 flat SRAM image (`python tools/ns4_dsp_ldr.py dsp_image_0_FX.bin --sram`), the SHARC oracle `sharc-fxlive`, the port's install words (`fx_live_install`), the ARM boot message scripts (`target/bulk/fx_core1.script`, `pno_core1.script`), the booted ARM image `target/settled.snap` (OS v1.66) for the delay method and the rate words. Tool: `tools/fx_mod_call_rate.py` (`advance`, `null`; tests `tools/tests/test_fx_mod_call_rate.py`).
- **Question:** how many times a second does the firmware call the A-Pan, Tremolo and Mod 2 routines, and does the port match?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Phase advance of one call | Exactly the rate word, at block count 1 and at 2, for all 16 types (A-Pan, Tremolo, `kFx2Type` 0 to 11) (s3) | VERIFIED (`fx_mod_call_rate.py advance`) |
| Calls per second | One per DSP pass, 21,701 (s2). Same on organ, piano and synth units | VERIFIED (the parts of s2) |
| Port until now | One call per 4 frames of the 43,402.34 Hz frame rate, 10,851 a second | code (`fw_mod1.rs`, `fw_mod2*.rs`, `fw_vibe_stage.rs`) |
| Consequence | Every A-Pan, Tremolo and Mod 2 LFO runs at **half the firmware speed**. The per call smoothers and the SPIN acceleration are half speed too | follows |
| Fix | `FirmwareFx::mod_call_rate` (`--fx-mod-call-rate`): one call per 2 frames. **Opt-in; the default is unchanged** | code, `fx::tests_mod_call_rate` |

## 2. Why one call is 2 frames of 43,402.34 Hz

| Fact | Evidence | Tag |
|---|---|---|
| A call processes `2 x block count` frames | [fx-mod1-call-count](fx-mod1-call-count.md) s2; the ring write pointers of s3 scale with the count | VERIFIED |
| The block count is 1 on organ and piano unit rows, 2 on synth rows | Boot script. Mod 1: [fx-mod1-call-count](fx-mod1-call-count.md) s3. CHOR `0xC1302` synth 2, `0xC13A4` piano 1, `0xE0F80` organ 1; CHOR var `0xC1410`, `0xC14B8`, `0xE0FEC` likewise | VERIFIED |
| The dispatcher calls a stage once per pass | [fx-mod1-pass-calls](fx-mod1-pass-calls.md) (D197) | VERIFIED |
| Piano and organ units run at `F = 43,402.34` Hz, synth units at `2F` | The ARM delay method `0xC01FF70C` turns `ms` into `ms * 5555.4993` and shifts it right by 6 for a synth unit and by 7 for a piano or organ unit (the flag byte of the delay object). `5555.4993` is `128 F / 1000`, so a synth line is written at `2F` samples a second and the others at `F`. The piano unit's EQ peaks land on the displayed Hz at `F` ([fx-eq-words](fx-eq-words.md) s4); the synth RM rate table is half the piano one and RM multiplies the step by `2^count` (s4) | VERIFIED |

So a piano unit does 2 frames a pass and a synth unit 4, and both make 21,701 passes a second. The B3 generator agrees: 2 frames of `F` per call ([dsp-frame-rate](dsp-frame-rate.md)).

The rate words are the same on every unit. At raw 64 the ARM writes `0x103200` for A-Pan and Tremolo on synth, organ and piano units, so their LFOs have the same Hz.

## 3. Oracle

`python tools/fx_mod_call_rate.py advance target/sram/core1_sram.bin` installs each stage at rate 64 and amount 64, dumps the context after 60, 61 and 62 calls and prints the step of the phase word:

| Slot, type | Phase word (offset from `I1`) | Step, count 1 | Step, count 2 |
|---|---|---|---|
| Mod 1: 0 to 3 (A-Pan, Tremolo) | -31 | `0x103200` | `0x103200` |
| Mod 2: 0, 1 (PHAS) | -23, -31 | `0x28E62`, `0x41900` | same |
| Mod 2: 2, 3 (FLANG) | -19 | `0x96DA6` | same |
| Mod 2: 4, 5 (CHOR) | -24 | `0x43200`, `0x74308` | same |
| Mod 2: 6, 7 (VIBE) | -25 | `0x83200` | same |
| Mod 2: 8, 9 (ENS) | -8 | `0xB200` | same |
| Mod 2: 10, 11 (SPIN) | -10 | `0xAA2E6` | same |

RM is different: its step is `rate word x 2^count`, so its Hz come out right with the port's 2 frame calls.

`null` compares the port with the oracle on white noise (residual over signal, fitted gain). The second column is what ships today:

| Slot, type | 2 frame port, oracle at count 1 | 4 frame port, oracle at count 2 |
|---|---|---|
| Mod 1: 0 to 3 | -121 to -125 dB | -121 to -125 dB |
| Mod 2: 0, 1, 4, 6, 7 | -101 to -123 dB | -101 to -123 dB |
| Mod 2: 5, 10, 11 | -75 to -84 dB | -75 to -84 dB |
| Mod 2: 2, 3, 8, 9 | -65 to -67 dB | -65 to -67 dB |

The shorter call costs no accuracy.

## 4. LFO rates

`Hz = rate word x calls per second / 2^32`.

| Stage | Raw 0 | Raw 64 | Raw 127 | Default port |
|---|---|---|---|---|
| A-Pan, Tremolo (`12800 + 16384 v`) | 0.065 | 5.36 | 10.58 | half |
| CHOR (`12800 + 4096 v`) | 0.065 | 1.39 | 2.69 | half |

## 5. Factory use

Programs per type, from [fx-usage-census.csv](data/fx-usage-census.csv); one program can appear in several rows.

| Type | Programs | Type | Programs |
|---|---|---|---|
| CHOR var | 55 | SPIN | 11 |
| CHOR | 48 | PHAS | 10 |
| A-PAN | 37 | FLANG, FLANG var | 5, 4 |
| VIBE var | 32 | ENS, ENS var | 2, 1 |
| TREM | 19 | PHAS var, TREM var | 1, 1 |
| A-PAN var | 17 | | |
| VIBE | 14 | | |

## 6. Limits

- No hardware recording of an LFO rate was compared. The result rests on the firmware image, the ARM and the oracle.
- The other per call stages were not rechecked: compressor, LP24, the amp stage and the reverbs. The reverb note's 10,850.6 blocks a second assumed a synth rate of `F`; whether the reverb block is affected is open.
- The same unit rates affect the delay helpers ([fx-delay-line](fx-delay-line.md), [fx-delay-feedback-words](fx-delay-feedback-words.md), [fx-delay-analog](fx-delay-analog.md)), which assume synth `F` and piano `F/2`. That is a separate change.

## Implications

- The default A-Pan, Tremolo and Mod 2 renders are wrong in LFO speed. Flipping `mod_call_rate` is the owner's decision.
- The "half the piano rate" question of the synth RM table ([fx-mod-types](fx-mod-types.md) s7.1) is answered: the synth call covers twice the frames at twice the rate, so both tables give the same Hz.

## Follow-ups

1. Correct the delay unit rates.
2. Recheck the call cadence of the compressor, LP24, amp and reverb stages.
3. A hardware clip of Tremolo at rate 127 should read 10.6 Hz, not 5.3.

## Reproduce

```bash
python tools/ns4_dsp_ldr.py target/DSP/dsp_image_0_FX.bin --sram target/sram
cargo build --release -p nord-sharc --bin sharc-fxlive
cargo build --release -p nord-tools --bin fx_live_install --bin fx_live_native
python tools/fx_mod_call_rate.py advance target/sram/core1_sram.bin
python tools/fx_mod_call_rate.py null target/sram/core1_sram.bin
```
