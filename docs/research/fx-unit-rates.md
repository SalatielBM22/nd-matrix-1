# Sample rate of the FX units: synth at twice the DSP frame rate (OQ21)

- **Checked:** 2026-12-22
- **Sources (local, never committed):** the booted ARM image (`target/settled.snap`, OS v1.66), the FX DSP image (`target/sram/core2_sram.bin`, `sharc-disasm`). Tool: `tools/fx_delay_unit_rate.py` (tests `tools/tests/test_fx_delay_unit_rate.py`).
- **Question:** at what sample rate does each FX unit run, and which parts of the port assumed another one?

Tags follow `.agents/rules/provenance-in-code.md`. `F = 43,402.34375` Hz is the DSP frame rate.

## 1. Short answer

| Unit | Sample rate | Assumed before |
|---|---|---|
| Synth (`L0 L1 L2 L6 L7 L8`) | `2F` = 86,804.69 Hz | `F` |
| Piano (`L4 L5 L10 L11`), organ (`L3 L9`) | `F` = 43,402.34 Hz | `F/2` |

The ratio of two to one was right. The absolute rates were half the true ones.

## 2. Evidence

| Fact | Tag |
|---|---|
| The ARM delay time method `0xC01FF70C` shifts its argument right by 7 when the delay object's first byte is set and by 6 when it is clear. The byte is set on organ and piano units and clear on synth units, so for one `kDlyRateClkDiv` a synth line gets twice the samples | VERIFIED (`fx_delay_unit_rate.py`) |
| The argument is the time in 1/128 DSP frames (`ms * 5555.4993`), so the two shifts give `2F` and `F` samples a second | VERIFIED: the organ line at 1000 ms is 43,402 samples ([fx-delay-tempo](fx-delay-tempo.md)) |
| The piano unit's EQ peaks fall on the displayed Hz at `F` | VERIFIED ([fx-eq-words](fx-eq-words.md) s4) |
| The synth ring modulator rate table is half the piano one, and the routine multiplies the step by `2^blocks` (2 on synth, 1 on piano), so both give the same Hz | VERIFIED words ([fx-mod1-call-count](fx-mod1-call-count.md) s3, s4) |

```bash
uv run --with unicorn python tools/fx_delay_unit_rate.py
```

| `kDlyRateClkDiv` 8192 | flag | samples | rate |
|---|---|---|---|
| Unit 0, 1 (synth) | 0 | 35,672 | 86,802 Hz |
| Unit 3 (organ), 4 (piano) | 1 | 17,836 | 43,401 Hz |

Units make one stage call per DSP pass, 21,701 a second: 4 synth frames or 2 piano and organ frames.

## 3. What depended on the old rates

| Stage | Default | Change |
|---|---|---|
| `delay_line` meters and ratio (`fw_delay_line.rs`) | off | Corrected. The meters update per block of 2 frames (two blocks a call in the synth routine `0x1208AF`, one in the piano `0x1206B0`), the ratio once per call. Meter time to 1/e: 0.12 s synth, 0.23 s piano and organ. Ratio: 0.23 s on all |
| `delay_analog_fw` low-pass and glide (`fw_delay_analog.rs`) | off | Corrected. Cutoffs 4.92 kHz synth and piano, 10.85 kHz organ; time constant 75 ms |
| `delay_fb_filter` corners (`fw_delay_fb.rs`) | **on** (D1152) | **Unchanged.** The words are right, the corners read from them are an octave low. `FirmwareFx::delay_fb_unit_rate` (`--fx-delay-fb-rate`) gives the firmware's |

The default filter against the firmware's, in Hz (feedback 0 to 127):

| `kDlyFbkFilt` | Default high-pass / low-pass | Firmware high-pass / low-pass |
|---|---|---|
| Off | 5 / 7,500 | 10 / 15,000 |
| LP | 5 / 750 to 1,000 | 10 / 1,500 to 2,000 |
| HP | 87.5 to 62.5 / 7,500 | 175 to 125 / 15,000 |
| BP | 87.5 to 50 / 750 to 1,000 | 175 to 100 / 1,500 to 2,000 |

The filter runs for Off too, so it is part of every program with the delay on (148 of 384 factory programs, [fx-usage-census.csv](data/fx-usage-census.csv)).

## 4. Limits

- No hardware recording was compared. The D1152 guard scored the default filter with the low corners.
- ASSUMED: the organ delay variant `0x1208D9` updates its meters once per call, as the piano routine does.
- Not rechecked: compressor, LP24, amp stages and reverbs. [reverb-stage-gain](reverb-stage-gain.md) counts 10,850.6 blocks a second from a synth rate of `F`.

## Implications

- Flipping `delay_fb_unit_rate` is the owner's decision; it needs the D22 guard numbers.
- Any future port of a per unit stage must take `2F` for synth chains.

## Follow-ups

1. Run the D22 guard with `--fx-delay-fb-rate`.
2. Recheck the cadence of the compressor, LP24, amp and reverb stages.
