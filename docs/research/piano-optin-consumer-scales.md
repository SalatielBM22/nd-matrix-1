# Why `--piano-slew-fw` and `--firmware-piano-chain` moved the piano by 13 to 14 dB

- **Checked:** 2026-12-22
- **Sources (local, never committed):** the factory backup `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, the v1.66 DSP and ARM images, `lle_golden --scenario smp-key` (program `Astoria Grand`, note 60, `ticks=6000`, velocities 32 / 64 / 100 / 127), `tools/piano_oq20_velocities.py` (`compare_pair`), a 384-program sweep of the factory bank. Prior work: [optin-batch-measurement](optin-batch-measurement.md) (the sweep that raised the question; branch `claude/gracious-goldberg-wk4g3f` until merged), [smp-slew](smp-slew.md) s6, [piano-slew-ring-gap](piano-slew-ring-gap.md), [piano-receiver-scale](piano-receiver-scale.md). Code: `piano/smp_unit.rs`.
- **Question:** the verified hold gain and receiver path make the render 14 dB quieter (slew) or add 22 clipping programs (chain). Which consumer of the verified values is wrong?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Cause

The verified values count in two different units, and the switches mixed them.

| Scale of the sample path | Unit it is counted per | Where it comes from |
|---|---|---|
| 0.55 (default), 0.5 (`--firmware-piano-bus`) | unit of **level word** (`F15`) | calibrated to clips (D331), EMPIRICAL |
| 0.7464 (`--firmware-piano-chain`), 2.0 (`--piano-smp-ring`) | unit of **SMP voice gain** (the number that multiplies the bus) | derived from the verified bus shift, ring word and FX path, VERIFIED stages |

The SMP voice gain is not the level word. The hold gain is `0.21875 * F15` (`HOLD_GAIN`, VERIFIED, [smp-slew](smp-slew.md) s6), on every `.npno` voice, whether or not the engine models the slew. So:

| Switch | Before | Error |
|---|---|---|
| `--piano-slew-fw` alone | hold gain 0.21875 applied on a level-unit scale | 13.2 dB too quiet: `20 log10(0.21875)` = -13.20 |
| `--firmware-piano-chain` alone | gain-unit scale applied to the level word, hold gain missing | 13.2 dB above its own unit; 2.65 dB above the default, which clips 22 more programs |
| `--piano-smp-ring` alone | same as chain, plus the extra voice the SMP mutes | the gap to the LLE moves with velocity (11 to 20 dB) |
| chain + slew, ring + slew | both factors present | correct pairing, unchanged by this fix |

The extra voice (stroke classes 1, 2, 3, 5, 6) is muted by the SMP (ramp `F-2 = F3 = 0`, VERIFIED, [smp-slew](smp-slew.md) s6). A scale counted per SMP gain must not start it.

## 2. Fix (opt-in only)

`piano/smp_unit.rs` pairs each scale with its gain unit:

| Scale unit | Voice not slewed | Voice slewed |
|---|---|---|
| level (default, bus) | 1 | `1 / 0.21875` (slew is the envelope shape only) |
| SMP gain (chain, ring) | `0.21875` | 1 |

Chain and ring also skip the muted extra voice, as the slew already did. The default multiplies by exactly 1.0; `render_hash` is bit-identical before and after (SHA-256 `3e2d1bbafe24058e520af8009dae483afdf54e764b76b560b511fb42e07c70b7`, 2,240,000 bytes). Chain + slew and ring + slew are numerically unchanged.

`--firmware-piano-bus` stays in the level unit. Its 0.5 is also a bus convention, so it could be argued to belong to the gain unit; nothing here measures it (follow-up).

## 3. LLE comparison

Held-window RMS, LLE minus native (dB). Positive: the LLE is louder.

| Variant | Build | vs LLE host, velocity 32 / 64 / 100 / 127 | vs LLE SMP lane, 32 / 64 / 100 / 127 |
|---|---|---|---|
| default | unchanged | -11.20 / -11.73 / -10.82 / -10.65 | -7.84 / -8.41 / -7.43 / -7.38 |
| slew | before | +8.15 / +8.27 / +8.19 / +8.28 | +11.52 / +11.58 / +11.58 / +11.54 |
| slew | after | -5.05 / -4.93 / -5.01 / -4.92 | -1.68 / -1.62 / -1.62 / -1.66 |
| chain | before | -13.85 / -14.38 / -13.47 / -12.81 | -10.49 / -11.07 / -10.08 / -9.54 |
| chain | after | +5.32 / +5.39 / +5.47 / +5.49 | +8.68 / +8.70 / +8.85 / +8.75 |
| chain + slew | unchanged | +5.50 / +5.61 / +5.53 / +5.62 | +8.86 / +8.93 / +8.93 / +8.88 |
| ring | before | -22.41 / -22.94 / -20.11 / -14.57 | -19.05 / -19.63 / -16.72 / -11.31 |
| ring | after | -3.24 / -3.18 / -3.10 / -3.07 | +0.12 / +0.14 / +0.29 / +0.19 |
| ring + slew | unchanged | -3.06 / -2.95 / -3.03 / -2.94 | +0.30 / +0.37 / +0.37 / +0.32 |

- `ring` without slew is the direct test of the pairing: the SMP lane is the post-stage ring in the same unit. After the fix it is within 0.29 dB at all four velocities (11 to 20 dB before, velocity dependent).
- `chain` now equals `chain + slew`. The remaining 5.4 dB under the LLE host is the open FX-stage gap of D358 (the LLE host is about 5 dB hotter than the verified `0.3732` path), not the SMP stage.
- `slew` alone moved from 8.2 dB under the LLE host to 5.0 dB over it: it is now the calibrated level unit with the slew as envelope (the default sits 10.7 to 11.7 dB over the LLE host).

## 3a. Key release against the LLE

The `smp-key` scenario releases the key at 5/8 of the run. SMP lane, `Astoria Grand`, note 60, windows from the note onset (RMS, dB of full scale):

| Velocity | Held 20 to 110 ms: LLE / ring + slew / ring | Release 130 to 150 ms: LLE / ring + slew / ring | Release 150 to 180 ms: LLE / ring + slew / ring |
|---:|---|---|---|
| 32 | -41.4 / -41.5 / -41.2 | -29.6 / -27.4 / -42.0 | -23.0 / -22.8 / -43.8 |
| 64 | -33.1 / -33.2 / -33.0 | -27.7 / -24.5 / -33.8 | -21.3 / -20.7 / -35.3 |
| 100 | -24.3 / -24.4 / -24.3 | -26.0 / -21.4 / -25.7 | -20.2 / -18.6 / -27.3 |
| 127 | -18.8 / -19.0 / -18.8 | -22.1 / -18.3 / -20.4 | -19.6 / -17.2 / -21.8 |

- Held level: `ring + slew` and `ring` are within 0.2 dB of the LLE at every velocity (EMPIRICAL, one program, one note).
- Release: the LLE plays a key-up sound that barely depends on velocity (3.4 dB over velocity 32 to 127, against 22.6 dB held). The slew path (key-up gain `0.21875 * F15`, [piano-attack-fw](piano-attack-fw.md)) follows it, within 0.2 to 2.4 dB at 150 to 180 ms. The engine-envelope key-up (`0.30 * level`, `ring` column) is up to 21 dB low at velocity 32.
- The 2 to 5 dB excess of the slew in the first 20 ms after release was not looked into.

## 4. Factory sweep

384 factory programs, notes 48 / 55 / 64 / 72 at velocity 100, 2 s, key release at 1.5 s, each switch alone against the default render. Change = absolute RMS change. New clip = the switch clips and the default does not.

| Switch | Build | Programs changed | Median | 90th percentile | Max | New clip |
|---|---|---|---|---|---|---|
| `--piano-slew-fw` | before | 150 | 14.36 dB | 18.09 dB | 20.02 dB | 0 |
| `--piano-slew-fw` | after | 150 | 3.92 dB | 5.77 dB | 11.35 dB | 3 |
| `--firmware-piano-chain` | before | 154 | 1.54 dB | 2.48 dB | 2.65 dB | 22 |
| `--firmware-piano-chain` | after | 154 | 11.58 dB | 16.21 dB | 16.95 dB | 0 |
| chain + slew | both | 154 | 11.81 dB | 15.42 dB | 17.37 dB | 0 |
| `--piano-smp-ring` | before | 154 | 4.90 dB | 7.45 dB | 11.21 dB | 42 |
| `--piano-smp-ring` | after | 154 | 5.07 dB | 7.68 dB | 8.39 dB | 0 |

The default render hash is equal on 384 of 384 programs between the two builds. Before the fix `--firmware-piano-chain` differed from the default by only `20 log10(0.7464 / 0.55)` = 2.65 dB (both missed the hold gain), which was enough to clip 22 programs that sit near full scale.

The 3 new clips of `--piano-slew-fw` (`Spin EP Whl`, `Studio Keys 1`, `Samba Mk II`) are all at the key release. The default render of these programs already peaks at 0.95 to 1.00. `--piano-keyup-fw` alone (on `main`) clips the same 3 programs (14 / 26 / 30 samples against 6 / 17 / 22). Section 3a shows that the key-release level is the firmware one.

## 5. Guard readiness

| Switch | Ready for the owner's 17-clip guard? | What to expect |
|---|---|---|
| `--piano-slew-fw` | yes | level of the default (main voice); the envelope is the SMP slew; the muted extra voice is off, so layered sounds are quieter than the default; the key-up sample is much louder than the default, as on the LLE (3 sweep programs clip there) |
| `--firmware-piano-chain` | only as a level-change measurement | `0.7464 * 0.21875` against 0.55: about 10.5 dB under the default main voice. It stays under D49 / D72: chain + slew matched the Velvet Grand Part A clip (-2.2 / -3.0 dB RMS) and contradicts the DSoundman clip |
| `--piano-smp-ring` | no | a measurement mode on the LLE SMP lane, not a DAC level |

## Implications

- No default moves. Both switches stay opt-in.
- The default engine starts the extra voice the SMP mutes (classes 1, 2, 3, 5, 6). On those sounds the default is about 6 dB over the firmware voice list (two equal strokes against one). The default is calibrated to clips (D331), so this is not changed here; it is a separate question for the owner.

## Follow-ups

1. Run the 17-clip guard with `--piano-slew-fw` (owner's PC). Check the key releases: a guard clip with staccato playing will move most.
2. Decide the unit of `--firmware-piano-bus`.
3. The 5 dB LLE host gap (D358) is still open.
4. The extra voice in the default engine (above).
