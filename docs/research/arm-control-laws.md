# Pedal, pitch stick and level control laws on the ARM

- **Checked date:** 2026-12-22.
- **Sources:** OS v1.66 `bank0_CODE.bin` / `bank0_SRAM.bin` run in the `arm_keydown` harness (MIDI over UART2), `tools/arm_control_laws.py`, the bit exact B3 processor port (`organ/b3_bass_fw`), the factory bank for one piano sound.
- **Question:** which `ASSUMED` control laws of `crates/nord-core/src` does the ARM compute, and what are they?

## 1. Candidates

| Law | Code | Can the ARM settle it? | Result |
|---|---|---|---|
| Organ Swell, `CC4` | `engine/pedals.rs` `organ_swell_gain` | Yes, except which word the B3 reads at runtime | s2, opt-in `--firmware-swell-law` |
| B3 swell floor 0.1 | `engine/pedals.rs:17` `B3_SWELL_FLOOR` | Partly: the floor is in the DSP, not the ARM | s4, same switch |
| MIDI Volume, `CC7` | `engine/midi_dispatch.rs:141` | Yes | s3, default since 2026-12-22 (`--legacy-volume-law` opts out) |
| Pitch bend law and direction | `engine/pedals.rs:405` `apply_bend`, `engine/pstick.rs:24` | Yes for piano, range 2 | s5, opt-in `--firmware-bend-law` |
| `CC11` consumer (Wah PED) | `engine/pedals.rs:194` | Not yet: the ARM stores `v / 128` in FX2 and PNO1 words, the reader is not proven | stays `ASSUMED` |
| Half pedal band 20 % | `engine/pedals.rs:14` `HALF_PEDAL_MIN` | No: it is the analog pedal jack, not modelled by the harness. The MIDI path is already firmware exact (D279) | stays `ASSUMED` |
| Program Levels ±12 dB | `engine/program_ops.rs:12` | Partly: s6 | stays `ASSUMED` |
| Output trim ±12 dB | `engine/output_routing.rs:27` | No: no such parameter in the 422-entry edit registry (an emulator extra) | stays `ASSUMED` |
| Aux KB / Extern curve 0.7 / 1.4 | `engine/aux_kb.rs:20` | Partly: s7 | stays `ASSUMED` |
| Piano Touch, `CC64`, soft, sostenuto, layer level, morph | `piano/touch_curve.rs`, `engine/pedals.rs` | Already settled (D88, D165, D279, D159, D166) | not redone |

## 2. Organ Swell (`CC4`)

The ARM writes `520 v^2 / 2^23` (`0x7FFFFF / 2^23` at 127) to the organ swell words. **128 of 128 values are bit exact** at `DM 0xB450D` (`tools/arm_control_laws.py swell`). `VERIFIED`.

The firmware keeps four swell words in an address table (`bank0_CODE.bin` offset `0xBB068`: `0xB458D`, `0xB454D`, `0xB450D`, `0xB44CD`). In the harness `CC4` writes `0xB450D` and `0xB458D` (and the Vox-side words), and **never `0xB44CD`**, the one the B3 processor reads (s4), also after dispatching `Edt_Org_kModel` = 0..5. `0xB44CD` is written at boot with the same law ([organ-output-law](organ-output-law.md)). That a pedal move reaches the B3 word on the instrument is `ASSUMED`; the likely reason it is not seen is that the harness program has no active B3 engine on that slot (not shown).

## 3. MIDI Volume (`CC7`)

The ARM writes one gain word per value to FX core 1 (`DM 0xC2893/4`, `0xC28A2/3`). It is geometric (linear in dB) between `v` = 1, 16, 32, 48, 64, 80, 96, 112, 127, and 0 at 0. The 9 knot gains are in `engine/control_laws.rs`. **Max error over the 128 values: 1.6e-6 dB** (`tools/arm_control_laws.py volume`). `VERIFIED` for MIDI `CC7`. The engine applies it to `pedals.volume`, so a Swell pedal in Volume function follows it too: `ASSUMED` for the jack. The position in the chain (before the master bus) is the engine's own.

## 4. B3 floor

The B3 processor `0x121E2B` reads the swell word at `DM 0xB44CD`. Its output is exactly linear in the word over a fixed bleed (residual below -114 dB, `VERIFIED` by `organ::b3_bass_fw::swell_oracle`). Measured on key 60 with one registration (`EMPIRICAL`, other keys and registrations not measured):

| `v` | 0 | 32 | 64 | 96 | 100 | 127 |
|---|---|---|---|---|---|---|
| RMS / RMS at 127 | 0.0910 | 0.1281 | 0.2922 | 0.5907 | 0.6370 | 1 |

The model is `sqrt(f^2 + (a w)^2 + 2 c f a w)` with `f = 0.091031` (-20.8 dB), `c = 0.3973` and `a` set so that `w = 1` gives 1. **Max error below 0.001 dB over the 128 values** (test: the law against the two end renders superposed; the superposition is checked against real renders at `v` = 8, 32, 64, 96, 112). A scalar floor `f + (1 - f) w` would err 1.3 dB. The test needs `NS4_WAVE_TABLES` and skips without it.

## 5. Pitch bend

With `Edt_Pno_kPStickEnable` on, the ARM rewrites the piano voice step word (`SMP DM 0x93909`). The offset is `floor((value - 8192) * 200 / 8192)` cents, up raises the pitch. **70 values, max error 7e-5 cents** (`tools/arm_control_laws.py bend`). `VERIFIED` for piano at its fixed range. `ASSUMED` for Synth, other ranges and the negative entries.

## 6. Program Levels (open)

The firmware has a "Volume Level Offset" knob (format `%+.1lf dB`, 0.5 dB steps, handler near `0xC014E700`). Its bounds come from a clamp function (`0xC0246324`) over a 128-entry float table in the object, so there is no fixed ±12 dB in the code read. Units of that table were not determined.

## 7. Aux KB curve (open)

The ARM holds velocity curve tables (`0xC02B3128`) picked per channel profile: type 0 selects curve 6, 1 curve 2, 2 curve 1. Dispatching `Edt_Ext_kVelCurve` = 0, 1, 2 changed no profile in the harness, so the menu to curve mapping is not proven. Fitted exponents of curves 1 to 3 are 1.76, 1.43 and 1.25: none below 1 for Soft.

## 8. Proposed default flips (owner decision, D22)

Gain in dB relative to full travel:

| `v` | Swell, now | Swell, ARM | B3, now | B3, ARM | `CC7`, now | `CC7`, ARM |
|---|---|---|---|---|---|---|
| 32 | -11.97 | -23.95 | -9.72 | -17.85 | -11.97 | -24.01 |
| 64 | -5.95 | -11.91 | -5.14 | -10.69 | -5.95 | -12.53 |
| 100 | -2.08 | -4.15 | -1.84 | -3.92 | -2.08 | -5.16 |
| 127 | 0 | 0 | 0 | 0 | 0 | 0 |

| Flip | Largest change | Recommendation |
|---|---|---|
| `--firmware-volume-law` | 19.9 dB (`v` = 7) | Flip: exact for MIDI. Check the Volume function of the pedal jack is acceptable |
| `--firmware-swell-law` | Vox, Farfisa, Pipe: 42 dB at `v` = 1 (both near silent), 25.2 dB at `v` = 7, 12 dB at `v` = 32. B3: 8.1 dB (`v` = 31) | Flip for Vox, Farfisa, Pipe. Hold B3 until `CC4` is shown to reach `0xB44CD` (s2) and the bleed is measured on more keys |
| `--firmware-bend-law` | under 1 cent | Little audible effect; flip with the others or leave |

No flip changes a render with the pedals at rest.

## Implications

The engine's linear pedal laws are about half as steep in dB as the firmware's.

## Follow-ups

- Show a `CC4` write to `0xB44CD` with a B3 program loaded (before a B3 default flip).
- Measure the B3 bleed for more keys and registrations.
- Find the reader of the `CC11` words (Wah PED).
- Run the bend on a Synth layer and on other ranges.
- Settle the Program Levels table and the Aux KB curve mapping.
