# The B3 percussion words are consumed by the B3 processor `0x121E2B`

Checked: 2026-12-21.

Sources (local, never committed, D20/D128): OS v1.66 container, factory bank v1.66, program `Bank A/B3 Old Forest` (percussion on, soft, slow, 2nd), the LLE (`lle_golden --scenario pno-key` with the existing `NS4_LLE_DM_RWATCH`, `NS4_LLE_PC_TRACE`, `NS4_LLE_DM_TRACE`, `NS4_LLE_DM_POKE`; no new trace code), `sharc-disasm`, the bit exact processor on the firmware machine (`organ/b3_bass_fw/perc_env_oracle.rs`). Builds on [organ-percussion-path](organ-percussion-path.md) (D284) and [organ-percussion-oracle](organ-percussion-oracle.md) (D289). [organ-level-lle-grid](organ-level-lle-grid.md) (PR 1018) independently found the same reading pcs.

Question: which routine consumes `DM 0xB44B6..0xB44C0` and `0xB44EB`, and what does each word do to the percussion (decay, level, harmonic)?

## 1. Consumer

| Item | Result | Tag |
|---|---|---|
| Routine | the B3 processor itself, `0x121E2B` (one pass of its `LCNTR = 2` loop per frame), PNO core 1 | VERIFIED (RWATCH, `sharc-disasm`, trace) |
| Reading pcs | `0x12216B` B44B6, `0x12216E` B44BA, `0x122171` B44B8, `0x122174` B44BC, `0x122177` B44C2, `0x122189` B44BE, `0x1221B3` B44CB, `0x1221B6` B44CC, `0x12221E` B44C0; `0xB44EB` sits in the second order section after them | VERIFIED (RWATCH); the `B44EB` place EMPIRICAL (listing) |
| Why D289 heard nothing | the processor keeps the percussion envelope in `DM 0xB44B4`. The D289 oracle never held the gate `DM 0xB44C2` positive, so it stayed at 0 and the partial had gain 0. The block, the weight and the carrier therefore looked dead | VERIFIED (tests `perc_env_oracle`; `perc_oracle` keeps its runs, renamed `with_an_uncharged_envelope_*`) |

## 2. The law

Per frame, `e` = `DM 0xB44B4` (listing `0x122168..0x12218C`):

```
(a, b) = gate B44C2 > 0 ? (B44B6, B44BA) : (B44B8, B44BC)
e      = clip(a e + b, -1, 1)
gain   = max(e, 0)^2 * B44BE
```

The gate is `1.0` after boot, `0` while keys are held and `0x34000000` (1.19e-7, positive) after the last key-up, so the envelope recharges only with no key down: single trigger.

| Word | Role | Value | Meaning at 43,402.34 frames/s | Tag |
|---|---|---|---|---|
| `0xB44B6` | charge pole | `0x3F7FC654` | `1 - a` = 8.80e-4, tau 26 ms | VERIFIED (state matches to 1e-4 over 600 frames) |
| `0xB44BA` | charge offset | `0x3A694800` | target `b / (1 - a)` = 1.012, clipped to 1; `BA = 0` gives no percussion at all | VERIFIED (test, LLE poke) |
| `0xB44B8` | decay pole, keys held | slow `0x3F7FFF58`, fast `0x3F7FFC10` | `1 - a` = 1.001e-5 / 6.008e-5 (6.0x) | VERIFIED |
| `0xB44BC` | decay offset | slow `0xB7C00000`, fast `0xB8668000` | target -2.29 / -0.91: the curve crosses 0 and the clip holds it | VERIFIED |
| `0xB44BE` | level | normal `0x3EB23278`, fast `0x3F013162`, soft `0x3DA452F0`, fast soft `0x3DEE4510` | linear: x 0.5 gives 0.5000 | VERIFIED |
| `0xB44C0` | dry gain of the other wheels | 0.7 / 1.0 | does not touch the percussion partial | VERIFIED |
| `0xB44EB` | soft boost | 1.0 with Soft, 0 with Normal | flat gain x 1.447 (1.447 to 1.460 over five pitches) | VERIFIED |
| `0xB44CB` | (was "carrier") | 2 x key weight | zeroing it changes the partial by +0.7 % | role open |
| weight `0x95241 + (n - 24) [+ 7]` | the partial | table | 2nd harmonic, or 3rd with +7; zeroing it silences the partial | VERIFIED |

Curve (from the law, `gain` = `e^2` from `e = 1`):

| | -6 dB | -20 dB | silent | legacy native -6 dB / -20 dB |
|---|---|---|---|---|
| Slow | 0.215 s | 0.537 s | 0.835 s | 0.381 s / 1.27 s (`tau` 0.55 s) |
| Fast | 0.064 s | 0.170 s | 0.283 s | 0.125 s / 0.41 s (`tau` 0.18 s) |

Levels against Normal slow (`BE` ratio, times 1.447 where `B44EB = 1`):

| | Firmware | Legacy native |
|---|---|---|
| Normal fast | 1.450 (+3.23 dB) | 1.0 |
| Soft slow | 0.3337 (-9.53 dB) | 0.5 (-6.02 dB) |
| Soft fast | 0.4838 (-6.31 dB) | 0.5 |

The `x 0.230537` (-12.75 dB) of D284 is the ratio of the `BE` words alone; it misses `0xB44EB`.

## 3. LLE pokes

`pno1` output, percussion part = run minus the run with only `B44C0 = 0.7`, note 60, frames 3,218 to 7,218, pokes at tick 300 (`CB` at tick 1,600). The recall of the program posts `B44BE = 0` and `B44C0 = 1.0`, so the plain LLE run is silent in the percussion; the pokes switch it on.

| Poke (on top of `C0 = 0.7`, `BE = 0x3EB23278`) | RMS | Against `on` |
|---|---|---|
| on | 4.523e-2 | 1.000 |
| `BE` x 0.5 | 2.262e-2 | 0.500 |
| `BE` soft, `EB = 1` | 1.509e-2 | 0.3337 |
| `BE` soft, `EB = 0` | 1.043e-2 | 0.2305 |
| `EB = 1` | 6.547e-2 | 1.448 |
| `BA = 0` | 0 | silent |
| `B6 = 1` (charge without leak) | 6.312e-2 | 1.40 (envelope higher at key-down) |
| `B8` fast / `BC` fast | 3.645e-2 / 3.771e-2 | faster decay |
| `CB = 0` | 4.553e-2 | 1.007 |

The envelope at key-down is below 1 in this scenario (the charge starts at boot), so the absolute values are not the instrument's; the ratios are. The line at 523 Hz (H2) carries the partial.

## 4. Native

`--b3-percussion-envelope on` (`organ/percussion_fw_env.rs`, default off, `render_hash` unchanged): the law above with the four level words, stepped per host sample in closed form. With it the drawbar dip is the constant firmware 0.7 (`B44C0`) while percussion is enabled, Normal and Soft, as with `--b3-percussion-gain on`: the legacy dip follows the envelope and would step the held drawbars up 3 dB when it reaches zero. On the B3 weight path that constant also multiplies the partial, so the ratios hold and the absolute partial is 0.12 x 0.7. Not changed: Poly percussion, the absolute level (Normal slow stays 0.12, ASSUMED).

## 5. Reproduce

Setup as [organ-level-firmware-oracle](organ-level-firmware-oracle.md) s2 (steps 1 to 4), with `boot_log.jsonl` copied to `$D/` as well as `$D/arm/`.

```bash
python3 tools/make_program_eeprom.py $D/arm/eeprom.bin ".reference/programs/Program/Bank A/B3 Old Forest.ns4p" $D/arm/eeprom-organ.bin
export NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2
NS4_LLE_DM_RWATCH=pno1:B44B0:32:200000 NS4_LLE_DM_RWATCH_FILE=rw.txt target/ci1100/release/lle_golden --dir $D --scenario pno-key --ticks 4000 --wav out
NS4_LLE_DM_TRACE=pno1:B44B0:64 NS4_LLE_DM_TRACE_FILE=dm.txt target/ci1100/release/lle_golden --dir $D --scenario pno-key --ticks 4000 --wav out
NS4_LLE_DM_POKE=pno1:B44C0:3F333332:300,pno1:B44BE:3EB23278:300 target/ci1100/release/lle_golden --dir $D --scenario pno-key --ticks 12000 --wav on
sharc-disasm $D/PNO/core1_sram.bin 0x2442B0 0x244480          # byte address = 2 x pc
NS4_WAVE_TABLES=<update .exe> cargo test --release -p nord-core --lib perc_env_oracle -- --nocapture
```

`lle_golden` exits non-zero here because the run has no pin; the files are written.

## Implications

- Percussion is part of the B3 processor: no chain install and no other slot is needed.
- Soft is -9.5 dB, not -6 or -12.75 dB; Fast is louder; the decay reaches silence.
- The LLE program recall never enables percussion (`BE = 0`); a panel edit does.

## Follow-ups

1. Hardware clip with percussion (Normal / Soft, Slow / Fast, one held note) to score the opt-in and to anchor the absolute level.
2. `0xB44CB` / `0xB44CC` and the 4th and 6th harmonic residue (-39 dB) of the partial.
3. What the ARM does with the gate under Poly percussion.
