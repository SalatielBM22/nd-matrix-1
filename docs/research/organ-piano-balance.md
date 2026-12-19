# Organ against piano level balance: native defaults against the firmware (the default organ is 12.7 dB over the firmware balance, but not organ-heavy at one note)

- **Checked:** 2026-12-17
- **Sources (local, never committed):** `tools/organ_piano_balance.py` (this PR) on `main` at `b44122530`; `ns4 render-patch` and `lle_golden --scenario pno-key` built with `cargo +1.100.0` (release); the factory bank programs of `factory_programs/Program/` (extracted from `Nord Stage 4 Factory Restore RevK v1.66.ns4b`); a golden directory with the unpacked images (`C:/tmp/lledir6`: `FX/ PNO/ ORG/ SMP/ SY/ arm/`). Numbers only: [data/organ-piano-balance.json](data/organ-piano-balance.json) (D20). Builds on [organ-level-per-engine](organ-level-per-engine.md), [piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md), [piano-layer-law-chain](piano-layer-law-chain.md), [lle-amp-stage](lle-amp-stage.md) addenda 9 to 14, D22, D85, D106, D113, D189, D225 (PR 927, in review: the B3 Wheels flip changes the B3 level law, so the B3 numbers here are the `main` B3 path), D292.
- **Question:** a listener who compared a hardware Nord Stage 4 clip (preset "A" by Filipe Martins) with this plugin hears the organ well above the piano in the plugin and not on the Nord. Is the default organ level (`K = 2.8`, +8.9 dB, EMPIRICAL) too high against the piano, measured against the firmware (LLE) as the main reference?

Tags per `.agents/rules/provenance-in-code.md`. Convention of `tools/compare_core_lle.py`: mono mix, RMS over 0.0875 to 0.2375 s after the first sound, note 60 velocity 100, LLE host words also in DAC terms (+6.02 dB). No default, no `render_hash` and no engine code changed (D22).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Against the firmware the native default has the organ too loud relative to the piano: +12.7 dB mean, +11.8 median (sd 5.2, range +3.1 to +24.7, n = 21 programs, all positive).** Organ = native with `--organ-fx off` (the LLE lane is taken before the program FX) against the LLE lane in DAC terms with the boot swell word removed; piano = native `--firmware-piano-chain` (the verified SMP-to-DAC arithmetic, see s5). B3 alone: +13.0 mean, +12.1 median (n = 19) | EMPIRICAL (n = 21; B3 19, Vox 1, Farfisa 1) |
| 2 | **`--organ-level chain` removes it: -3.4 dB mean, -3.4 median (sd 5.7, range -12.5 to +11.7, n = 21)** against the same firmware balance (organ FX off, piano on `--firmware-piano-chain`); with the piano on its default (2.4 dB under the firmware path, s2) it reads -0.9 mean, -0.8 median | EMPIRICAL |
| 3 | **The native default piano is 2.4 dB under the firmware path** (default minus `--firmware-piano-chain`: -2.4 mean, -2.7 median, sd 0.6, n = 30), a different, known gap ([piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md) s1: legacy 0.55 against 0.7464, -2.65 dB) | EMPIRICAL (30 of 30 programs; matches the VERIFIED -2.65 dB legacy-to-chain scale gap of the cited note) |
| 4 | **But at note 60, velocity 100 the native default balance is not organ-heavy: organ minus piano is -2.6 mean, -3.3 median (sd 6.5, n = 27) and the organ is louder than the piano in only 8 of 27 programs.** Both facts hold because the firmware balance puts the organ far under the piano (mean -13.6 dB, n = 21) and the default `K` lifts it by about 11 dB | EMPIRICAL |
| 5 | **The organ ignores velocity and chord size, the piano does not.** Same file, default flags: B3 Old Forest balance +4.0 dB at velocity 100 and **+11.9 dB at velocity 40**; Windhoek B3 II +11.9 and **+20.3**; a five-note chord at velocity 100 moves both by a similar amount. Soft playing is where the organ gets "much louder" than the piano with the default, the native piano follows velocity; the firmware velocity law was not measured here, so how far the firmware balance moves at soft velocity is open | EMPIRICAL (3 programs, s4) |
| 6 | **Recommendation: keep the default, do not flip it on this evidence; offer the `chain` level as the tested opt-in and ask for the hardware clip before any change** (s6). The firmware cannot settle it: the hardware clips of the organ are louder than the LLE lane by a term the LLE does not produce, which is the very thing `K` was fitted to | decision for the owner (D22) |

## 2. Per program table

Levels in dBFS (held window, mono, note 60, velocity 100). `Organ` and `Piano` are native default flags, the organ section alone and the piano section alone of the same program file (s7 for how). `Native balance` = Organ - Piano. `LLE organ` = the `pno-key` host word in DAC terms, plus the boot swell word `4.154 dB` (the lane carries pedal 100, the native chain law the neutral swell). `Native balance` is the product (program FX on both sides). The two error columns use the organ with `--organ-fx off`, because the LLE lane is taken before the program FX; the piano keeps its program FX (no flag removes them). `FW balance` = LLE organ - native piano on `--firmware-piano-chain`. `Def error` = (default organ FX off - default piano) - FW balance; `chain error` = (`--organ-level chain` organ FX off, `--tone-source` of the engine - piano on `--firmware-piano-chain`) - FW balance. `n/a` = no LLE sample (the program hits the per-pass step limit with 18 installed slots, as in [organ-level-per-engine](organ-level-per-engine.md) s1) or the section is silent at note 60.

| Program | Engine | sei | Organ | Piano | Native balance | LLE organ | FW balance | Def error | Chain error |
|---|---|---|---|---|---|---|---|---|---|
| B3 Chords n Solo | B3 | 4 | -22.2 | -22.5 | 0.3 | -33.9 | -14.1 | 14.6 | -3.4 |
| B3 Jazz Split | B3 | 4 | -21.3 | -20.8 | -0.5 | -29.7 | -8.9 | 8.5 | -3.8 |
| B3 Old Forest | B3 | 5 | -17.6 | -21.6 | 4.0 | -21.4 | -2.4 | 3.1 | -12.2 |
| B3 Praise Split | B3 | 4 | -24.7 | -21.1 | -3.6 | -33.6 | -15.2 | 11.8 | -6.4 |
| B3 Shade | B3 | 4 | -15.2 | -21.1 | 5.9 | -31.7 | -13.3 | 19.5 | 3.6 |
| NS4 Palette | B3 | 7 | -34.2 | -22.2 | -12.0 | -55.9 | -36.3 | 24.7 | -3.1 |
| The Gospel II | B3 | 4 | -23.6 | -21.0 | -2.6 | -33.2 | -14.8 | 12.5 | -4.8 |
| B3 Bassline | B3 | 4 | -22.0 | -21.1 | -0.9 | -35.0 | -16.6 | 15.7 | -1.1 |
| B3 Dual Samba | B3 | 4 | -22.2 | -21.1 | -1.1 | -30.1 | -11.7 | 10.8 | -5.4 |
| Solo n Walk B3 | B3 | 4 | -16.1 | -22.8 | 6.7 | -22.4 | -2.3 | 6.8 | -9.4 |
| B3 70s Rock | B3 | 4 | -21.3 | -22.0 | 0.7 | -28.9 | -9.6 | 17.8 | 3.5 |
| B3 Reggae | B3 | 4 | -24.7 | -21.1 | -3.6 | -32.4 | -14.0 | 10.8 | -3.4 |
| Windhoek B3 II | B3 | 4 | -10.8 | -22.7 | 11.9 | -27.2 | -7.1 | 6.9 | -12.5 |
| B3 Squabble | B3 | 4 | -26.1 | -21.1 | -5.0 | -35.3 | -16.9 | 12.1 | -5.8 |
| B3 Synth Layer | B3 | 5 | -25.1 | -21.1 | -4.0 | -31.8 | -13.4 | 9.7 | -10.2 |
| Ready ta Scream | B3 | 4 | -15.3 | -22.7 | 7.4 | -30.0 | -10.0 | 17.5 | 2.9 |
| Vibra-Spin Whl | B3 | 5 | -30.2 | -21.4 | -8.9 | -44.8 | -26.1 | 21.6 | -1.8 |
| B3 Meditation II | B3 | 5 | -26.2 | -21.1 | -5.1 | -38.3 | -19.9 | 15.1 | -2.3 |
| B3 Praise Bass | B3 | 4 | -23.7 | -21.1 | -2.6 | -28.2 | -9.8 | 7.4 | -7.9 |
| Tiny Transistor | Farfisa | 4 | -16.3 | -22.5 | 6.1 | -24.5 | -4.6 | 9.8 | 11.7 |
| Vintage Vox J3 | Vox | 4 | -32.6 | -22.8 | -9.8 | -39.0 | -18.9 | 10.6 | 1.1 |
| Door Knob | Vox | 4 | -31.7 | -22.5 | -9.3 | n/a | n/a | n/a | n/a |
| Church Layer 1 | B3 | 7 | -28.9 | -21.7 | -7.2 | n/a | n/a | n/a | n/a |
| Space Drama II | Pipe2 | 5 | -37.4 | -22.3 | -15.1 | n/a | n/a | n/a | n/a |
| Cathedral Pipes | Pipe2 | 5 | -27.6 | -22.6 | -5.0 | n/a | n/a | n/a | n/a |
| Rehearsal Pipes | Pipe1 | 5 | -26.0 | -22.7 | -3.3 | n/a | n/a | n/a | n/a |
| 90s Organ | Pipe1 | 5 | -43.0 | -30.3 | -12.7 | n/a | n/a | n/a | n/a |
| Ballad Layer Whl, Wormhole Organ, Nox Split | | 7, 5, 5 | silent at note 60 | | | | | | |

`sei` is `section_enable_i`. Programs with `sei` 7 (NS4 Palette, Ballad Layer Whl, Church Layer 1) are the factory programs that have organ and piano sections on at once; the other rows pair the organ of an organ program with the piano layer stored in the same file (a piano layer at its stored level; the piano reads -17.8 to -30.3 dBFS, -21 to -23 for most programs). The zone and split of a program are not modelled: Ballad Layer Whl, Wormhole Organ and Nox Split give a silent organ at note 60.

### Aggregate (dB, mean / median / sd, n)

| Quantity | All | B3 | Vox | Farfisa | Pipe1 | Pipe2 |
|---|---|---|---|---|---|---|
| Native balance, defaults (Organ - Piano) | -2.6 / -3.3 / 6.5, 27 | -1.0 (20) | -9.5 (2) | +6.1 (1) | -8.0 (2) | -10.0 (2) |
| Native balance, `--organ-level legacy` | -2.2 / -1.9 / 7.0, 27 | -1.0 (20) | -18.3 (2) | +6.1 (1) | -1.0 (2) | -3.4 (2) |
| Native balance, `--organ-level chain` (piano default) | -15.2 / -15.4 / 9.2, 27 | -15.2 (20) | -16.3 (2) | +5.3 (1) | -18.9 (2) | -21.0 (2) |
| **Firmware balance (LLE organ - piano chain)** | **-13.6 / -13.4 / 7.6, 21** | -13.8 (19) | -18.9 (1) | -4.6 (1) | none | none |
| **Default error vs firmware (organ FX off)** | **+12.7 / +11.8 / 5.2, 21** | +13.0 (19) | +10.6 (1) | +9.8 (1) | none | none |
| Chain error vs firmware (organ FX off, piano chain) | -3.4 / -3.4 / 5.7, 21 | -4.4 (19) | +1.1 (1) | +11.7 (1) | none | none |

Vox and Farfisa have one LLE sample each: read them as single points. Vox is the engine where `chain` and the firmware agree to 1.1 dB, as in [organ-level-per-engine](organ-level-per-engine.md).

## 3. What the LLE judges and what it does not

- **Judges:** the level of the organ lane of the firmware (PNO core 1 lane to the FX host, with the ARM words of the program), in one run per program, at one note. The census ([organ-level-per-engine](organ-level-per-engine.md)) showed the chain level of the firmware lane (Vox +0.6 dB, B3 -3.5 dB) against `--organ-level chain`; this note adds that, against the verified piano path, that balance holds across 19 B3 programs (chain error -4.4 mean, sd 4.6).
- **Does not judge:** hardware clips are louder than the LLE lane through a term the LLE does not produce (FX core 2 inert, the gated Vox unit stage, the recording gain, the real pedal; [lle-amp-stage](lle-amp-stage.md) addendum 14). `K = 2.8` is a fit of the organ clips to the piano clips (D85, D106, D113) and is a hardware-derived lift, so the firmware cannot say whether it is right; it can only say that the firmware lane alone does not contain it. If hardware is 8.9 dB hotter than the lane for the organ and not for the piano, the default balance is near the hardware (the default error would be about 4 dB, order of magnitude), and the listener's observation would then come from the cases of s4 rather than from `K`.
- **The piano is not an LLE measurement.** `lle_golden` does not voice the piano (no SMP chip or sample library, [core-vs-lle-audio](core-vs-lle-audio.md), scenario table: piano "Blocked"). The firmware-side piano is `--firmware-piano-chain`, the composition `0.7464 u g` of three verified stages ([piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md) s1, "not one co-simulated run").
- **One note, one velocity, held-window RMS.** A decaying piano is read at its tail (0.0875 to 0.2375 s), which understates its attack against a sustained organ; the loudness a player hears at the attack is higher for the piano than this RMS. This favours the organ by an amount not measured here.
- **FX:** the LLE lane is taken before the program FX; the error columns use the organ with `--organ-fx off`. The product balance (columns Organ and Piano, FX on) includes the program FX on both.

## 4. Velocity and chord sweep (default flags, balance = organ minus piano, dB)

`tools/organ_piano_balance.py --sweep`, organ-only and piano-only file of the same program, held window.

| Program | Notes | Vel 40 | Vel 70 | Vel 100 | Vel 127 |
|---|---|---|---|---|---|
| B3 Old Forest | 60 | +11.9 | +7.1 | +4.0 | +1.9 |
| B3 Old Forest | 48 60 64 67 72 | +9.7 | +4.8 | +1.8 | +0.2 |
| Church Layer 1 | 60 | -4.0 | -6.5 | -7.2 | -8.1 |
| Church Layer 1 | 48 60 64 67 72 | +0.2 | -1.6 | -2.1 | -2.2 |
| Windhoek B3 II | 60 | +20.3 | +15.2 | +11.9 | +8.4 |
| Windhoek B3 II | 48 60 64 67 72 | +12.4 | +7.4 | +4.1 | +1.2 |

The piano moves about 10 dB between velocity 40 and 127 (Old Forest: -29.6 to -19.5); the organ does not move. In the real mixed Church Layer 1 the organ is under the piano at every velocity of the single note. The organ-heavy cases are programs whose organ is loud (Windhoek B3 II, Ready ta Scream, Solo n Walk B3, Tiny Transistor: +6 to +12 dB at velocity 100) and soft playing of any program.

## 5. Why this is a negative for "the default is organ-heavy at one note" and a positive for "the default is far over the firmware"

- At note 60 velocity 100 the default organ is under the piano in 19 of 27 programs (median -3.3 dB), so a "much louder organ" is not the general picture at that velocity.
- The firmware balance puts the organ 13.6 dB under the piano (median -13.4, n = 21); the default is 12.7 dB over that (organ FX off). Moving the default to `chain` would bring the median to -3.4 dB and put the organ 15 dB under the piano in the product at velocity 100 (the `chain` row above, -15.2 mean).
- The two readings are not in conflict: the firmware lane without the hardware term is far under the piano; the hardware clips say the organ is louder than that lane. Which of the two the Nord Stage 4 hardware follows at the same preset is the open question the listener's clip can answer.

## 6. Implications and recommendation

| Option | Effect (organ minus piano, native, note 60 velocity 100, medians) | Against firmware | Against hardware clips (D85, D113) |
|---|---|---|---|
| **Keep** (`K`, Vox 1.7) | -3.3 dB | +11.8 over | fits by construction |
| `chain` default | -15.4 dB (organ level against the default, `chain` minus default: B3 -14.2, Vox -6.8, Farfisa -0.8) | -3.4 (median), sd 5.7 | the clip fits (+8.9 dB) are lost: unverified |
| Middle (`K` lowered by 4.5 dB, half the +8.9 dB) | about -7.8 dB | about +8 over (mean) | not fitted: arithmetic only, not recommended |

**Recommendation: keep the default.** The firmware cannot judge `K` (s3), the single-note balance does not show an organ-heavy default (s4, row 4), and `chain` would drop the organ by 14 dB (B3), 7 dB (Vox) and 1 dB (Farfisa) against a hardware fit that nothing here refutes. The number that decides it: the default is +12.7 dB over the firmware balance, but the hardware clips (the only oracle for `K`) already ask for +8.9 dB of that; if the hardware clips are taken at face value, about 4 dB of the 12.7 dB would remain (an order-of-magnitude argument: the clip fit used the native piano default, not the firmware path, so the two references differ by 2.4 dB). A flip to `chain` needs the hardware clip of the preset. If the clip shows the organ under the piano by the `chain` amount the owner can flip with D22 (`--organ-level chain` exists and is tested); until then the opt-in stands.

What would give a verdict:

1. **A hardware clip of Filipe Martins' preset "A" (ask the user):** the exact preset name or `.ns4p`, one clip with the organ and one with the piano layer played alone at similar velocities (or both layers with the other muted on the panel), and the drawbar and volume settings. With it the same tool gives the organ-minus-piano level of the hardware directly, and the question "is the default organ too high" becomes a measurement. I have not guessed which program "A" is; the local `.reference/NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm` is the demo already used for the clip fits and has not been confirmed to be the same preset.
2. **Velocity of the clip:** s4 shows the balance moves 8 dB between velocity 40 and 100 at fixed organ level; a clip at soft velocity changes the answer by that much.

## Follow-ups

1. Hardware clip of the preset (above).
2. A native velocity law check for the piano against the firmware ([piano-touch-curves](piano-touch-curves.md)): the sweep suggests the soft-velocity balance is where a listener notices the organ.
3. LLE samples for Pipe and the 3 Vox programs that hit the step limit (follow-up 3 of [organ-level-per-engine](organ-level-per-engine.md)), which leaves Pipe and Vox balance unmeasured against the firmware.
4. A program where organ and piano are really layered with levels set by the sound designer: only three exist (`sei` 7), and one is silent at note 60; a zone-aware run would add Ballad Layer Whl.

## 8. A:11, the program of the hardware validation (added 2026-12-17)

The display label `A:11` is the first location of the library (`location_index` 0; `A:11` .. `A:88` run in octal-like order, so `Pearl Upright` is `A:23`, see [piano-decay-attack](piano-decay-attack.md)). In the factory bank it is **NS4 Palette** (row 6 of the s2 table). Decode (`ns4 inspect --json`): `section_enable_i` 7 (organ, piano and synth on in scene I), `section_enable_ii` 4 (scene II is organ only); organ **B3**, layer A only, drawbars `[0,0,8,8,0,8,0,0,5]`, organ layer level 0.299; piano A **Grand** level 0.992, piano B **Electric** level 0.425; synth A, B and C enabled; no split.

| Measure (note 60, velocity 100, scene I) | Value |
|---|---|
| Organ alone / piano alone (A + B), default flags | -34.2 / -22.2 dBFS: **organ -12.0 dB under the piano** |
| Organ alone with `--organ-level legacy` | same as default (-34.2): balance -12.0 |
| Organ alone with `--organ-level chain` | -59.5 dBFS: balance **-37.3** against the default piano (-39.9 against the firmware-path piano) |
| LLE organ lane (neutral swell) / firmware balance | -55.9 dBFS / **-36.3 dB** |
| Default error vs firmware / chain error | +24.7 / -3.1 dB |
| Whole program, all sections, default / chain | -21.2 / -21.1 dBFS (the piano carries the program; synth alone -36.2) |

Why the default organ sits 22 dB over the firmware here: the organ layer level 0.299 is applied linearly by the default path (-10.5 dB) and squared by the firmware law (-21.0 dB, `(v / 127)^2` as in [piano-layer-law-chain](piano-layer-law-chain.md)), on top of the `K` lift. Chain follows the squared law.

Velocity and chord, default flags, organ minus piano (dB): single note 60: -3.7 (vel 40), -8.7 (70), -12.0 (100), -15.3 (127); chord 48 60 64 67 72: -2.0, -7.0, -10.2, -13.0.

**What this says about the listener's observation.** For A:11 in scene I the native default organ is *under* the piano at every velocity and chord tested, by 2 to 15 dB, so a louder organ is not reproduced by these renders. The firmware puts it 36 dB under; the default puts it 12 dB under; the clip fits (`K`) are why. Candidates not measured here: the plugin playing scene II (organ only, `section_enable_ii` 4) so no piano sounds, the plugin's own program load or host velocity (a soft host velocity moves the balance up to -2 dB), the pedal or volume (CC 4, the swell word), and Leslie and amp FX of the organ. The hardware clip of A:11 is the video segment of s9. A:11 does not support lowering the default organ: the default already has it quieter than the piano.

> **Update 2026-12-18 ([a11-organ-balance](a11-organ-balance.md)):** the s8 numbers (organ -34.2 dBFS, balance -12.0) are the legacy B3 path; since D225 the B3 default gives organ -48.4 and balance -26.1 for A:11 (`--legacy-b3` reproduces -34.2). The cause of the owner's report found there is in the plugin (Levels group written from the host defaults once a level parameter moves), not in the organ level law.

## 9. A:11 against the hardware clip of the video (added 2026-12-17)

The repository has the Part A video locally (`.reference/NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm`, Opus 48 kHz) and the validation script `tools/emu_vs_hw.py`, so s8 is checked against hardware audio instead of asking for a WAV. Segment: A:11 at 6 to 46 s (OLED window in [video_part_a_programs.json](data/video_part_a_programs.json)); notes and velocities from the Transkun stream (`--events-from transkun`, 304 notes in the window); the native renders replay the same notes. Spec: [emu_vs_hw_a11_balance.json](data/emu_vs_hw_a11_balance.json); metrics only (no audio): [emu_vs_hw_a11_balance_results.json](data/emu_vs_hw_a11_balance_results.json).

```powershell
cd tools
uv run --with numpy --with scipy python emu_vs_hw.py `
  --video "..\.reference\NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm" `
  --backup "..\.reference\Nord Stage 4 Factory Restore RevK v1.66.ns4b" `
  --ns4 C:\tmp\target-organk\release\ns4.exe --spec ..\docs\research\data\emu_vs_hw_a11_balance.json `
  --workdir WORK --events-from transkun --out result.json
```

Emulator minus hardware, dB; negative = native quieter. The `RMS` column is the overall level difference. The band columns are **relative to each recording's overall RMS** (`bands_delta_db` of `tools/emu_vs_hw.py` subtracts the whole clip's level first), so they show spectral balance, not absolute band levels; the absolute band difference is the band column plus the `RMS` column (default sub band: -2.2 + -1.7 = -3.9 dB).

| Variant | RMS | sub | low | mid | presence | brilliance | centroid Hz |
|---|---|---|---|---|---|---|---|
| default | -1.7 | -2.2 | 0.0 | 0.0 | +2.4 | +1.5 | +60 |
| `--organ-level legacy` | -1.7 | same as default | | | | | |
| `--organ-level chain` | -2.1 | -2.9 | +0.1 | -0.1 | +2.6 | +1.5 | +59 |
| `--firmware-piano-chain` | +0.5 | -2.7 | -0.1 | 0.0 | +2.3 | +1.6 | +61 |
| chain + piano chain | +0.2 | -3.1 | -0.1 | -0.1 | +2.4 | +1.6 | +61 |

**Reading.** The whole program is within 1.7 dB of the hardware in level (default); the spectral balance is within 2.4 dB per band relative to the overall level (sub -2.2 to presence +2.4), which is up to 3.9 dB absolute in the sub band (default; chain: 5.0 dB, sub), so against the real Nord the native A:11 is not loud overall and nothing here shows an organ excess. `default` and `chain` differ by only 0.4 dB in total level: in A:11 the organ (layer level 0.299, drawbars `[0,0,8,8,0,8,0,0,5]`) is 12 dB (default) or 37 dB (chain) under the piano, so it barely enters the mix in either. The clip is a mix; it cannot say how loud the organ alone was on the hardware, so a hardware organ level 12 dB higher than ours would raise the clip RMS by about 3 dB, which the -1.7 dB offset cannot exclude but does not suggest.

**Not shown.** One 40 s segment, one transcription (Transkun, a piano transcriber, on a program it labels `other`), YouTube audio; the video does not say which scene was played; the 8 to 20 kHz band is not ranked. The user's report is about the plugin sounding organ-heavy: the native render of the same notes does not, so the cause is more likely in what the plugin plays (scene, velocity, host controls) than in the organ level law, and needs the exact plugin setup (DAW, program shown, scene, notes played) to reproduce.

## 10. Listening opinion of an AI model on A:11 (hypothesis, added 2026-12-18)

**Status: hypothesis, not a measurement.** The Antigravity CLI (`agy`, model `gemini-4-neon-high`) was given five 15 s mono WAVs of A:11 (a hardware excerpt from the video, native default, native `chain` + `--firmware-piano-chain`, native organ only, native piano only) and asked to listen and estimate organ minus piano. It ran read-only with no repository access and wrote no files. The hardware excerpt is YouTube audio. Its words are a language model's, so only the parts it computed from the native WAVs are checkable; nothing here changes the recommendation in s6.

| Claim | Basis stated by the model | Check against the numbers above |
|---|---|---|
| Hardware: piano dominant, organ barely audible, pad and hall reverb prominent | Listening | Not checked. Consistent with s8, where the organ is under the piano at note 60 |
| Hardware organ minus piano about -20 dB (range -18 to -24, medium confidence) | Inferred by comparing the hardware excerpt with the organ-only render; the organ cannot be separated in the hardware mix | Inference only. It sits near the `chain` side, but s9 found default and `chain` within 0.4 dB in total level, so it cannot separate them either |
| Native default: -8 dB over the clip, organ unmistakable between piano attacks | Level of the organ-only and piano-only renders: -27.8 and -20.0 dBFS | Consistent. The single-note balance in s8 is -12.0 dB; a chord and FX raise it |
| `chain` + piano chain: -21 dB, close to the hardware balance | Regression of file 3 on files 2 and 4, R² 0.9948, organ -10.7 dB against default | The -10.7 dB is not reconciled with the s8 single-note drop (-34.2 to -59.5, 25 dB). Unexplained; the clip has chords, velocities and FX that the single note does not |
| Hardware synth pad about 15 to 20 dB stronger near 1.1 to 1.6 kHz and a longer reverb tail | Spectral comparison | Not checked. It is a separate difference from the organ level and is not covered by s9 |

**Reading.** The opinion leans the same way as the follow-up below (a hardware organ clip) but adds no number that settles `K`. It is a reason to ask for an organ-only or piano-only hardware clip of A:11, not a reason to change the default. The pad and reverb gap is worth its own check.

## 7. Reproduce

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-organk'
cargo +1.100.0 build --release -p nord-core --bin ns4 -p nord-tools --bin lle_golden
cd tools
uv run --with numpy python organ_piano_balance.py `
  --ns4 C:\tmp\target-organk\release\ns4.exe --lle C:\tmp\target-organk\release\lle_golden.exe `
  --lle-dir DIR --base-eeprom DIR\arm\eeprom.bin --programs-root factory_programs `
  --work WORK --json out.json
uv run --with numpy python organ_piano_balance.py --ns4 C:\tmp\target-organk\release\ns4.exe `
  --lle x --lle-dir x --base-eeprom x --programs-root factory_programs --work WORK `
  --sweep B3_Old_Forest,Church_Layer_1,Windhoek_B3_II --json sweep.json
```

`DIR` is a golden directory with the unpacked images (`FX/`, `PNO/`, `ORG/`, `SMP/`, `SY/`, `arm/`), as in [lle-fx-stage-install](lle-fx-stage-install.md); `factory_programs/` holds the extracted `Program/Bank */*.ns4p` of the factory bank. The tool isolates a section by changing only `section_enable_i` (file byte 83, bits 1 to 3: organ 4, piano 2, synth 1; EMPIRICAL, the layout was found by diffing `ns4 convert` outputs and is checked against `ns4 inspect --json` for each program, B3 Old Forest renders: 4 sounds as the organ, 2 as the piano, 1 silent). The checksum bytes are not rewritten; the render does not verify them ([lle-amp-stage](lle-amp-stage.md) addendum 28). The first listing of the 384 programs takes minutes and is cached in `WORK/programs.json`; the 30 measured programs take about 12 minutes with the LLE.

`--sweep NS4_Palette` gives the A:11 velocity rows.

Local files needed: `.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b` (to extract `factory_programs/`), and for the LLE half a golden directory (`C:/tmp/lledir6` here) built from the OS v1.66 images (`target/fw_unpacked/`). Without the LLE, `--skip-lle` gives the native columns only.
