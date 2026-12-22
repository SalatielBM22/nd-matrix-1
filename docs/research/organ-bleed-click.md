# Organ tonewheel leakage, Click Level and the vibrato/chorus bank against the ARM

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 and v1.68 update files; `bank0_CODE` / `bank0_SRAM` under `target/fw_unpacked/`; `tools/arm_b3_wheel_law.py`; [organ-weights](organ-weights.md), [organ-tone-source](organ-tone-source.md), [arm-bulk-tables](arm-bulk-tables.md), [dsp-frame-rate](dsp-frame-rate.md), [keydown-zones](keydown-zones.md). Only addresses, counts and derived levels are recorded.
- **Question:** which `ASSUMED` parts of the native vibrato/chorus bank, key click (including High = +6 dB) and tonewheel bleed (Clean, Vintage 1, Vintage 2) can the firmware settle?

## 1. Result per item

| Item | Was | Firmware says | Status, error | Needs real audio |
|---|---|---|---|---|
| Tonewheel bleed: law | 0.008 x (0.75 x two octaves up + 0.40 x one octave up), on the B3 model's wheel buses, the default `B3Wheels` path included; the law replaces it | a 79 x 79 wheel matrix added to the drawbar weights (s2) | VERIFIED: 0 differing words over 47 vectors per mode; float form within 1 unit of 2^-23 | whether the SHARC path or the analog stage adds further noise |
| Clean | scale 0 | no leakage | VERIFIED, exact | no |
| Vintage 1 | scale 1.0 (-42 dB class) | matrix / 2^14, sources from 12 slots below upwards | VERIFIED (ARM words) | no |
| Vintage 2 | scale 1.5 (+3.5 dB over V1) | matrix / 2^12 (**+12.04 dB** over V1) and all source slots | VERIFIED (ARM words) | no |
| Click Level High | +6 dB louder click (`click_scale` 2.0) | **no louder click**: a per-wheel weight curve, 0 to -5.81 dB (s3) | VERIFIED, gain error 9.1e-7; the +6 dB is rejected | what High sounds like on the instrument |
| Click burst itself (noise, 1.8 / 2.4 kHz, Q, 2.5 ms, levels 0.16 / 0.06 / 0.05) | ASSUMED | no noise generator found: a B3 key-down is weight words only (s4) | stays ASSUMED | **yes**: transient spectrum, length and level of a recorded key-down and key-up |
| Bank: wheel 0 = MIDI 24 | ASSUMED | ARM key map | VERIFIED ([organ-weights](organ-weights.md) s2) | no |
| Bank: A4 = 440 | ASSUMED | ladder is C1 -0.35 cent at the DSP frame rate and default tune word | VERIFIED to 0.35 cent (D504) | the instrument's crystal ([dsp-frame-rate](dsp-frame-rate.md)) |
| Bank: gain `raw / 2^23` | ASSUMED | ARM sends `0x3F7FFFFE` for `0x7FFFFF` | VERIFIED, bit exact | no |
| Bank: table follows vibrato on/off | ASSUMED | level = vibrato-enable byte (s5) | VERIFIED (ARM side) | how audible the detune is |
| Bank: Fine Tune value to cents | ASSUMED | edit `0x35` (-50..50) is cents: index `trunc(v * 64 / 50) + 0x1F3`, 0.78125 cent steps | VERIFIED: 0 index mismatches over 101 values (`tools/arm_fine_tune.py`), max 0.75 cent from the menu value | no |
| B3 scanner V1..C3 (rate 6.85 Hz, 0.75 / 1.5 / 2.5 ms, 50 % chorus) | ASSUMED | type words are 0 for every type ([arm-bulk-tables](arm-bulk-tables.md) s4); only an on/off flag reaches the DSP | stays ASSUMED | **yes**: a held note in V1..V3, C1..C3 |

## 2. Tonewheel Mode

- The handler of `0x8D` maps the edit value through `0xC02BBC30` to 0 / 1 / 2 and stores it at `+0x1C` of every sender object, with the dirty byte `+0x38`. The consumer (open in [organ-tone-source](organ-tone-source.md)) is `0xC00BD9E0`, reached from the record updates `0xC00BDC2C` and `0xC00BE348`.
- A sender holds 79 integer weights (`+0x10`, wheel = slot + 12) and 79 leakage words (`+0x14`). For mode 1 or 2 it writes `leak[i] = (sum_j M[j][i] w[j]) >> s`, with `M` the byte matrix at `0xC02B114C + 79 * 24` and `(s, j)` = `(14, j >= i - 12)` for Vintage 1, `(12, all j)` for Vintage 2. The word sent is `(w[i] + leak[i]) * curve[i]`.
- One unit weight in slot 0 leaks into slot 1 at -84.3 dB (V1) and -72.2 dB (V2), into slot 48 at -50.0 dB (V2). Note 60 at drawbars 16', 8', 5 1/3', 4' with Vintage 2 gives leakage on 49 slots, the largest -42 dB under the strongest direct weight.
- Only the B3 family uses these sender objects. The Pipe bank engine and the Vox sender have no such sum.

## 3. Click Level

- The handler of `0x8E` maps the edit value through `0xC02BC66C` to mode 1 (Normal) or 2 (High) and calls `0xC00C25EC`, which selects a table of doubles and resends every weight: mode 1 `0xC027C2B0` (all 1.0), mode 2 `0xC02B0838` (element `slot + 26`: 0.00 to -5.81 dB, monotonic towards high wheels).
- Its other call, `0xC0020E44`, sends the same three words for all tables (the first element of each is 0).
- Key-down under both settings (notes 36, 60, 96): same message count, same ticks, same addresses. 24 to 26 values differ, by the curve only: -0.02 dB at note 36, -0.27 dB at 60, -4.92 dB at 96. Voice-record weights are scaled like the rest.

## 4. The native key click

The B3 key-down writes its weight words in one burst (ticks as in [keydown-zones](keydown-zones.md) s6) and no noise source is set up. The audible click of the firmware is then the weight step plus whatever the generator's voice records do with it. The native noise burst has no counterpart, so its constants cannot be fitted to firmware words. `--organ-key-click off` removes it for comparisons (D345). The transient of the firmware stage (`--b3-processor on`) could be measured against a recording once one exists.

## 5. Vibrato-enable link

`0xC011CB98..0xC011CBB8` stores `(value == 1)` of `0x16C` per layer. The organ apply loads that byte (`ldrb [0xC059FF5C + 0x458 / 0x459]`) and passes it unchanged as the level of the bank programmer `0xC022D9F0` (`0xC01209C4`, `0xC0120C60`). The vibrato type ids are not arguments.

## 6. Commands

```bash
uv run --with unicorn python tools/arm_b3_wheel_law.py locate target/fw_unpacked/bank0_CODE.bin
uv run --with unicorn python tools/arm_b3_wheel_law.py verify target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/settled.snap
uv run --with unicorn python tools/arm_b3_wheel_law.py keydown target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/zone.snap
NS4_WAVE_TABLES=<OS update zip> cargo test -p nord-core --lib wheel_law
```

`locate` covers v1.66 and v1.68 (identical content); `verify` and `keydown` run v1.66 addresses. The edit-value maps are read from the image: dispatching the two ids in the harness reaches no handler.

## Implications

- `--b3-wheel-law on` (D500) gives the native B3 the firmware leakage and High curve. Default off.
- The legacy `+6 dB` of High and the 0.008 / 1.5x bleed remain only as `ASSUMED` behaviour of the default render (D503).

Cost: one retarget with all 79 slots driven, Vintage 2 and High, takes 4.5 us (release build, one
timing on a 4-core cloud container, not a unit test). It runs on the audio thread only when keys,
drawbars, octave, law or options change; one 48 kHz sample lasts 20.8 us.

## Follow-ups

1. Recording of a single B3 key (Normal and High, Clean and Vintage 2) and of V1..C3.
2. The percussion sender gets the same curve and leakage in the ARM; apply it with the percussion work (D465, PR 1037).
3. The B3 Bass senders (56 and 68 slots) and the `--b3-processor` stage do not apply the law yet.
