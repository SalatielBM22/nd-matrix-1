# A:11 NS4 Palette: organ louder than the piano in the plugin, not on the hardware (the plugin drops the program's levels once a level parameter moves)

- **Checked:** 2026-12-18
- **Sources (local, never committed):** the second hardware video `z0UQuhlwkWI` (A:11 plays 0 to 19 s, [ref-video-z0uqu](ref-video-z0uqu.md)); `tools/emu_vs_hw.py` with the `zq_a11` segment of [ref_video_z0uqu_segments.json](data/ref_video_z0uqu_segments.json) (2 to 18 s, 59 Transkun notes); `tools/program_level_sweep.py` (this PR); `ns4` built from this branch (B3 Wheels with `K` is the B3 default since D225); `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; plugin code `crates/nord-plugin/src/{program_hold,core_sync,params,loader}.rs`. Numbers only: [data/a11_organ_balance.json](data/a11_organ_balance.json) (D20). Builds on [organ-piano-balance](organ-piano-balance.md) s8 to s10, D22, D218.
- **Question:** the owner reports that in the plugin the organ of the first program of Bank A (A:11, `NS4 Palette`) is much louder than the piano, and not on the hardware. Why?

Tags per `.agents/rules/provenance-in-code.md`. No default and no engine code changed (D22).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **With the program's own levels the native organ is far under the piano, not over it.** A:11 has organ layer A level 0.299, piano A 0.992, piano B 0.425. At note 60, velocity 100 the organ alone is -48.4 dBFS and the piano alone -22.2: **organ minus piano -26.1 dB** (default), -37.2 (`--organ-level chain`). Velocity 20 to 127: -11.6 to -29.5 (default). A five-note chord: -11.0 to -28.1. The organ is never louder than the piano | EMPIRICAL (one program; numbers in the JSON) |
| 2 | **The earlier note had -12.0 dB (organ -34.2) for the same program** ([organ-piano-balance](organ-piano-balance.md) s8). That was the legacy B3 path; the B3 Wheels default (D225, merged since) squares the layer level like the firmware does (0.299 gives -21 dB instead of -10.5 dB, and the rest of the B3 path changed), so the organ dropped 14.2 dB. The same binary with `--legacy-b3` gives -34.2 (the old number) and with the default -48.4, so the shift is the default change, not this run | EMPIRICAL (one binary, flag on and off) |
| 3 | **The plugin does not always play the program's levels.** `Stage4Params::sync_to_engine` writes the whole Levels group from the host parameters as soon as one level parameter differs from its value at the program load (`program_hold`, D218; `observe` arms the group, `sync_levels` then writes `organ_a_level 0.8`, `organ_b 0`, `piano_a 0.85`, `piano_b 0`, `synth_a 0.75`, `synth_b`, `synth_c` 0, each times `master_level 0.8`). For A:11 that is organ 0.299 to **0.64**, piano A 0.992 to **0.68**, piano B 0.425 to **0**: the organ rises 13.2 dB (squared law, 0.64 against 0.299) and the piano falls 7.5 dB (-22.2 to -29.7 dBFS at note 60, velocity 100: the level law plus the lost piano B), so the balance moves **+20.6 dB** (-26.1 to -5.5) | VERIFIED (defaults in `params.rs`, `core_sync.rs::sync_levels`, group list in `program_hold/group.rs`; the render below applies the same numbers by program edit, the plugin binary itself was not run) |
| 4 | **With those host levels the organ is louder than the piano at soft playing and near it at normal velocity:** note 60 organ minus piano **+9.0 dB at velocity 20, +2.8 at 40, -1.5 at 64, -3.4 at 80, -5.5 at 100, -9.0 at 127** (default); chord +9.2, +2.9, -1.3, -3.3, -5.4, -8.2. The organ ignores velocity, the piano does not (s3 of [organ-piano-balance](organ-piano-balance.md)). A host that sends a low fixed velocity (a DAW piano roll default, a controller with a soft curve) therefore gives an organ that sits over the piano | EMPIRICAL (engine render, 6 velocities, 2 note sets) |
| 5 | **The clips cannot measure the hardware organ level, they only exclude the piano loss.** Raising only the organ layer from 0.299 to 0.8 (host value, program piano kept) moves the clip RMS by +0.3 to +1.0 dB on both clips (s2b), because the piano carries the mix. What makes the host-levels variant worse on the second clip (RMS -10.3 against -6.4) is the lost piano level (0.992 to 0.68, piano B off), and on the Part A clip the host variant fits the bands better (score 0.61 against 1.46) but the level worse (-7.4 against -2.2). So the evidence that the hardware has the organ under the piano is the stored program level with the verified squared law (VERIFIED `(v/127)^2`, organ 21 dB down) and the agy estimate (hypothesis, about -15 dB), not the clip RMS | EMPIRICAL (two clips, five organ levels) |
| 6 | **No change to the organ level law or the default `--organ-level` is warranted.** The law gives the right answer for the program levels (organ 26 dB under the piano, hardware has no loud organ); the fault, as far as this evidence goes, is the plugin replacing the program's Levels group (finding 3). Fix candidates are in s6; none is applied here because the plugin was not run and D218 chose group ownership on purpose | decision, see s6 |

## 2. A:11 and the clip

`ns4 inspect --json`: `section_enable_i` 7 (organ, piano, synth), organ B3 layer A (drawbars `[0,0,8,8,0,8,0,0,5]`), organ layer B level 0.756 (not enabled in scene I), piano A Grand 0.992, piano B Electric 0.425, synth A 0.512, B 0.213, C 0.323. A:11 is also the plugin's default program (`library_program` default `A:11`, [daw-plugin](../specs/daw-plugin.md)).

`zq_a11` segment, 2 to 18 s of the video, replay of the Transkun notes (59) at their velocities. Emulator minus hardware, dB; band columns relative to each recording's total; `RMS` absolute.

| Variant | sub | low | mid | pres | brill | centroid Hz | RMS |
|---|---|---|---|---|---|---|---|
| default | -4.1 | -1.1 | -0.6 | -2.5 | -6.7 | -13 | **-6.4** |
| `--organ-level chain` | -3.9 | -1.1 | -0.6 | -2.5 | -6.7 | -14 | -6.4 |
| `--firmware-piano-chain` | -4.3 | -1.1 | -0.4 | -2.3 | -6.5 | -5 | -4.0 |
| organ level chain + piano chain | -4.2 | -1.1 | -0.4 | -2.3 | -6.5 | -6 | -4.0 |
| organ only (`section_enable_i` 4) | -0.0 | -0.4 | -0.4 | -5.3 | -13.4 | -84 | -27.6 |
| piano only (2) | -4.2 | -1.1 | -0.2 | -2.4 | -6.5 | -5 | -6.5 |
| synth only (1) | +1.0 | +0.2 | -5.0 | -13.5 | -19.5 | -192 | -19.1 |
| organ only, `chain` | +0.8 | -3.4 | -3.3 | +1.4 | -5.7 | -65 | -35.5 |
| piano only, piano chain | -4.2 | -1.1 | -0.1 | -2.2 | -6.4 | -3 | -4.0 |
| **host levels** (organ 0.64, piano A 0.68, B 0, synth A 0.6) | -1.9 | -0.5 | -1.0 | -3.9 | -8.8 | **-65** | **-10.3** |
| host levels, `chain` | -2.3 | -0.8 | -1.5 | -2.6 | -7.2 | -58 | -11.9 |

Reading: the program levels give a clip whose total is the piano (default -6.4, piano only -6.5, organ only -27.6 against the hardware). The hardware clip carries the piano and no organ the program levels do not already explain. The host levels lose 3.9 dB of piano and raise the organ by 20 dB at the clip, so the level match gets worse (RMS -10.3) and the tone gets darker. The hardware organ and piano cannot be separated in the mix (one YouTube track, mono in the metric), and the organ level barely moves the clip RMS (s2b): the clips do not measure the hardware organ level. The piano is 2.4 dB under the firmware path (`piano-chain` raises the clip to -4.0, [piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md)), a separate known gap.

### 2b. Both hardware clips side by side (current build, D225 default)

Emulator minus hardware. Part A (`_zksT69H30c`, Filipe Martins' performer of the first report, A:11 at 6 to 46 s, 304 Transkun notes, spec [emu_vs_hw_a11_balance.json](data/emu_vs_hw_a11_balance.json)) and the second video (`zq_a11`, 2 to 18 s, 59 notes). `legacy-b3` is the pre-D225 B3 path. Score = mean absolute band delta below 8 kHz (lower is better).

| Variant | Part A RMS | Part A score | Part A pres / brill | Part A centroid Hz | 2nd video RMS | 2nd video score | 2nd centroid Hz |
|---|---|---|---|---|---|---|---|
| default | -2.2 | 1.46 | +2.5 / +1.5 | +60 | -6.4 | 2.98 | -13 |
| `legacy-b3` (old default) | -1.7 | 1.25 | +2.4 / +1.5 | +60 | n/a | | |
| organ level 0.5 only | -2.1 | | +2.5 / +1.4 | +60 | -6.2 | | -13 |
| organ level 0.64 only | -1.9 | | +2.3 / +1.3 | +57 | -5.9 | | -17 |
| organ level 0.8 only (host value) | -1.5 | | +2.0 / +1.0 | +49 | -5.2 | | -25 |
| piano only | -2.3 | 1.60 | +2.5 / +1.6 | +69 | -6.5 | 2.87 | -5 |
| organ only | -25.6 | 2.14 | -4.2 / -4.1 | -58 | -27.6 | 3.92 | -84 |
| host levels (all seven) | -7.4 | 0.61 | +0.4 / +0.5 | +7 | -10.3 | 3.23 | -65 |

Reading: on both clips the whole program is the piano (default vs piano only: 0.1 dB apart), the organ alone sits 23 to 27 dB under the clip, and raising the organ layer to the host value costs nothing in clip fit (it moves RMS by 1 dB and the centroid by 11 to 12 Hz). The Part A clip is slightly darker than ours (centroid +60 Hz means ours is brighter), and more organ moves it the right way (bands nearer zero) while the second clip, whose centroid is already -13 Hz, goes the wrong way. The two performers' passages disagree on direction, so neither is evidence for or against a hardware organ level. The score difference of the host variant is the piano loss, not the organ.

## 3. Velocity and chord matrix (native, organ minus piano, dB)

`tools/program_level_sweep.py`, organ-only and piano-only file of the same program (section bits by `global.section_enable_i`), held window, default flags unless named.

| Levels | Notes | Law | Vel 20 | 40 | 64 | 80 | 100 | 127 |
|---|---|---|---|---|---|---|---|---|
| program | 60 | default | -11.6 | -17.8 | -22.1 | -24.0 | -26.1 | -29.5 |
| program | 48 60 64 67 72 | default | -11.0 | -17.1 | -21.3 | -23.2 | -25.3 | -28.1 |
| program | 60 | `chain` | -22.7 | -28.9 | -33.2 | -35.1 | -37.2 | -40.6 |
| host | 60 | default | **+9.0** | **+2.8** | -1.5 | -3.4 | -5.5 | -9.0 |
| host | 48 60 64 67 72 | default | **+9.2** | **+2.9** | -1.3 | -3.3 | -5.4 | -8.2 |
| host | 60 | `chain` | -2.1 | -8.3 | -12.6 | -14.5 | -16.7 | -20.1 |

The whole program (all sections) at note 60: program levels -35.7 (vel 20) to -17.8 (vel 127) dBFS, host levels -35.4 to -24.3: with the host levels the program no longer follows velocity (the organ is flat at -35.2 dBFS), it reads louder at soft velocity and 6.5 dB quieter at 127. That change of dynamics is what the ear hears as "organ over piano".

**What the plugin sends.** `crates/nord-plugin/src/midi.rs` turns the host's note velocity (0..1) into `round(v * 127)` clamped to 1..127 and passes it to the engine unchanged; with no velocity from the host the plugin tests use 100, the editor keyboard 88 (GUI mouse velocity, [piano-felt-upright-soft](piano-felt-upright-soft.md)). So the rows 64 to 100 of the matrix are the usual cases (a piano-roll default is often 64 to 100; a controller played softly reaches 20 to 40), and the complaint needs the host levels plus a velocity of about 64 or less to reproduce the organ being at or over the piano.

## 4. What the hardware does there

The real Nord Stage 4 stores the levels in the program and applies them whenever the program is recalled; there is no "host parameter" layer. The firmware squares the organ layer level (`(v / 127)^2`, VERIFIED [organ-output-law](organ-output-law.md)), so 0.299 is -21 dB, the same law as the default B3 path now. The hardware organ ignores velocity (no velocity word was found on the organ path, [organ-percussion-path](organ-percussion-path.md), [organ-keydown-weights](organ-keydown-weights.md); not re-checked here) and the piano follows it, so soft playing raises the organ against the piano on the hardware too; with the program's levels the organ stays 11 dB (velocity 20) or more under the piano in the emulator.

## 5. Opinion of an AI model (hypothesis, not a measurement)

**Status: hypothesis, not a measurement.** The Antigravity CLI (`agy`, model `gemini-4-neon-medium`, isolated, read-only) got the hardware video excerpt (2 to 18 s), the hardware audio and four 16 s native renders (default, host levels, organ only, piano only), and was told to compute with Python through `uv`. It ran 9 min. Its computations were not reproduced here; the hardware clip is YouTube audio and the hardware layers cannot be separated.

| Claim | Basis stated | Check |
|---|---|---|
| Hardware: piano leads, a soft organ and synth bed under held chords; on the OLED/panel frame the Piano fader is near maximum, Organ low (3 to 4 LEDs), Synth mid | listening and watching the video | Not checked frame by frame; consistent with the program levels (piano 0.99, organ 0.30, synth 0.51) |
| Hardware organ minus piano about **-15 dB, range -10 to -20** (organ and synth together are an upper bound near -10.6) | power NNLS of the clip on the native stems, 10 ms envelope and STFT (-8.8, -5.4 to -8.4 dB), then corrected for the synth | Inference. The native default is at -20.3 (agy) and -26.1 (this note, note 60 at velocity 100): same side, the same order |
| Native default organ minus piano **-20.3 dB** (OLS on the stems, R2 0.93) | OLS `y = a organ + b piano` | Same direction as s3 (-11 to -29 over velocity) |
| Native host levels organ minus piano **+0.2 dB** over the clip, **+9.0 dB in the 13.5 to 15.5 s sustain tail** (organ gain +12.6 dB, piano -7.7 dB against default; R2 0.69) | OLS and a tail window | Matches s3: organ gain +13.2 dB, piano -7.5 dB by this note's numbers; the tail (held chord, piano decayed) is where the flat organ shows |
| `2` (program levels) is much closer to the hardware than `3`: tail minus active -8.3 dB (hardware -7.7, host levels -1.7), centroid 885 Hz (host levels 799) | computation | Consistent with the centroid and RMS columns of s2 |

Reading: the opinion points the same way as the measurements: the hardware has the organ under the piano (about 15 dB by its estimate, wide) and the program-level render is the closer one. The tail result is the sharpest: with the host levels a held chord ends in an organ-dominated sustain, which is what "organ much louder than the piano" would sound like.

## 6. Decision and fix candidates

**Decision:** no change to the organ level law, `K`, or the default `--organ-level` (D22: the evidence does not point at the law; with the program's levels the native default is already organ under piano). Not applied: a plugin change, because the plugin was not run here and the cause rests on code reading plus an engine render with the same numbers. The owner can confirm in one step: load A:11, touch no level control, play; then move any level knob (or reload a project that saved a moved level) and listen again. If the organ jumps, finding 3 is the cause.

Fix candidates, in order of size, all in `nord-plugin` and all needing a plugin test (the Levels group is `Group::Levels` in `program_hold/group.rs`):

1. **Arm per parameter, not per group, for Levels.** When the host moves one level, write only the moved level (and keep the program value for the others). Baselines are already stored per entry (`Entry::baseline`); `sync_levels` would take the moved set. This keeps D218 (the host wins for what it touched) and removes the 20 dB jump of the untouched layers.
2. **Show the program's levels in the level parameters after a load** (set the host parameters to the program's values, as the editor does for the panel), so that arming a group writes the same numbers the program had. Loses nothing; needs the parameter set from the audio-safe load queue.
3. Leave as is and document: the Levels group is the host's once touched.

A hardware organ-only or piano-only recording would still settle the absolute organ level (the clips cannot), but the report is explained without it: the hardware has no host-level step.

## 7. What this does not show

- **The plugin binary was not run** (no host here): finding 3 is code reading plus an engine render with the same level numbers applied by program edit. The scenario "a level parameter moved" is the one the code allows; which DAW action moved it for the owner is unknown (an automation lane, a restored project, a knob, a plugin that writes parameters on load).
- **One program, one clip, one performer.** The clip cannot give the hardware organ level (the layers are mixed in one track).
- **Velocity:** the plugin plays whatever the host sends; the table gives the dependence, not the owner's velocity.
- The synth section of A:11 (-19.1 dB at the clip alone, the known synth gap, PR 943 and PR 944) adds to both variants and is unchanged here.

## 8. Reproduce

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-a11'
cargo +1.100.0 build --release -p nord-core --bin ns4
cd tools
uv run --with numpy --with scipy python emu_vs_hw.py --video ..\.reference\ref-video-z0uqu\z0UQuhlwkWI.mkv `
  --backup "..\.reference\Nord Stage 4 Factory Restore RevK v1.66.ns4b" --ns4 C:\tmp\target-a11\release\ns4.exe `
  --spec ..\docs\research\data\ref_video_z0uqu_segments.json --workdir WORK --events-from transkun --only zq_a11 --out result.json
# extract Program/Bank A/NS4 Palette.ns4p first (ns4 backup ... --extract)
uv run --with numpy python program_level_sweep.py --ns4 C:\tmp\target-a11\release\ns4.exe --program NS4_Palette.ns4p --work WORK --json sweep.json
```

## Implications and follow-ups

1. Plugin: per-parameter arming for Levels (candidate 1) is done in [D328](../decisions/D328-the-plugin-arms-the-levels-group-per-parameter-moving-one.md), with tests that moving one level or the master level leaves the others at the program's values (`level_rearm_tests.rs`). Bean `ns4-a11l`, `ns4-aswe`.
2. OQ58 closed by D328 (code and tests; not confirmed in the owner's DAW, the plugin binary was not run).
3. The B3 default shift of D225 changed the organ-minus-piano numbers of [organ-piano-balance](organ-piano-balance.md) (s8 at -12.0 is the pre-D225 path); that note carries a pointer here.
