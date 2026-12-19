# Organ level against every organ hardware clip: the lane says +12 dB, the clips say 0 dB, the balance against the piano says neither flip is supported (negative, default stays)

- **Checked:** 2026-12-18
- **Sources (local, never committed):** `tools/emu_vs_hw.py` (release `ns4` of this branch, `cargo +1.100.0`) on the Part A video (`_zksT69H30c`, video-confirmed notes) and the second video (`z0UQuhlwkWI`, Transkun notes, [ref-video-z0uqu](https://github.com/ymatrix1/nd-matrix-1/pull/943) PR 943: segment file, program map and piano numbers), the v1.66 factory backup, `tools/organ_level_guard.py` (this PR), `ns4 render-patch --note 60 --velocity` for the velocity check. Numbers only: [organ-level-hw-guard.json](data/organ-level-hw-guard.json) (D20, D128). Builds on [firmware-parity-audit](firmware-parity-audit.md) s3.2, [organ-level-per-engine](organ-level-per-engine.md), [organ-piano-balance](organ-piano-balance.md) s1, s5, s6, s8 to s10, [keydown-zones](keydown-zones.md) s4, [organ-output-law](organ-output-law.md), D22, D85, D113, D189, D292, D315.
- **Question:** the parity audit has the native default organ +12.7 dB over the firmware balance, while `--organ-level chain` (the verified chain) sits 13.4 dB under the B3 clip. Where is the term between the lane and the clips, does `chain` (or any level) pass a regression guard on all organ hardware clips, and should the organ follow velocity as the firmware does?

Tags per `.agents/rules/provenance-in-code.md`. Emulator minus hardware, dB. `score` is the mean absolute band delta over five bands **relative to each signal's own total** (lower is better), so it cannot see a level change; `RMS` is the absolute difference and is the only column a level change moves, but it includes the unknown gain of each upload. No default and no engine code changed (D22).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **There is no contradiction, there are two different references.** The lane of the firmware (LLE, bank x swell x 1.6 x 1.3, FX path 0.3732) is the verified `chain` (Vox +0.6 dB, B3 -3.5 dB median, [organ-level-per-engine](organ-level-per-engine.md)); the recordings of the real instrument are 4 to 19 dB louder than that lane (`chain` RMS delta -3.8 to -18.9 dB on 9 of 10 clips, mean -10.5 dB absolute) and about at the default (mean -3.3 dB, mean absolute 3.7 dB). A stage between the lane and the recording is missing from the LLE (FX core 2 input, the gated Vox unit stage, the real pedal, the recording gain: OQ24); `K` is the clip fit of it | EMPIRICAL (10 clips) |
| 2 | **The missing term is not one common gain.** The same lane arithmetic leaves the firmware piano chain (`--firmware-piano-chain`) at +7.0 to +12.0 dB over its clips in Part A and -3.6 to -8.4 dB under them in the second video, while the organ chain is 6 dB (Part A) and 15 dB (second video) under its clips. A master or recording gain would move organ and piano the same way | EMPIRICAL |
| 3 | **`--organ-level chain` fails the guard on every rule.** Score: mean 5.57 to 5.92, worst clip +2.72 (rule: not worse, none worse than +0.3). Level: mean absolute RMS 3.7 to 10.5 dB. Balance: organ minus piano -8.2 to -14.0 dB (Part A) and +2.1 to -6.6 dB (second video). `legacy` fails the same rules (5.57 to 6.00, +2.38, 3.7 to 10.0, -11.1 and -5.3 dB). Decision D334: the default stays, `chain` stays opt-in | EMPIRICAL |
| 4 | **The organ does not follow velocity in the firmware, so the native organ must not.** The key handler `0xC00BF890` receives the curve value but no sender uses it; ARM messages for velocity 1, 32, 64, 127 equal those of 100 for B3, Vox, Pipe1 (VERIFIED negative, [keydown-zones](keydown-zones.md) s4). The native default render of note 60 at velocity 40 and 127 differs by 0.00 dB for B3, Vox and Farfisa and 0.09 dB for Space Drama II (Pipe2 + a synth section); test `level_velocity_tests` pins all five models. The soft playing balance of [organ-piano-balance](organ-piano-balance.md) s4 is therefore the piano following the velocity, as on the instrument | VERIFIED (firmware, run), EMPIRICAL (native sweep) |
| 5 | **Farfisa ignores the level law and that happens to be right against the clips.** Chain, legacy, firmware and default give the same Farfisa render; the Tiny Transistor clip is -0.8 dB from the hardware, while the lane arithmetic would put it 11 dB under. Why the law does not reach that bus is not traced; no change | EMPIRICAL (n = 1 clip, n = 2 LLE) |

## 2. The level path, stage by stage

| Stage (organ layer to the output) | Law | Tag | Where it is checked against hardware |
|---|---|---|---|
| Drawbar and key weights | B3 `W(key, footage)` tables, Vox row map `0.2475` per slot, Pipe weights `0.01526` per key and drawbar; no velocity | VERIFIED (captured key-down, run) | Lane against the LLE: B3 and Vox, [organ-level-per-engine](organ-level-per-engine.md) |
| Swell / pedal | `520 v^2 2^-23` (`0x95B42`, boot v = 100: +4.15 dB under 127) | VERIFIED (sender, bit exact) | The clips do not state the pedal; the engine uses neutral = 127 |
| Layer level | `(v / 127)^2` (`0xC011AB8C`) | VERIFIED | A:11 (layer 0.299) is the one program where it matters, [organ-piano-balance](organ-piano-balance.md) s8 |
| Chain words | `1.6` (`0xB2ECF/D0`) x `1.3` (`0xB2FF0/1`) | VERIFIED (run, D189) | LLE lane = chain (Vox +0.6 dB) |
| FX output path | `2 x 0.1866 = 0.3732` of full scale | VERIFIED (run) | piano chain; engine unit = DAC fraction is ASSUMED |
| **`K = 2.8` (Vox 1.7)** | between the oracle lane and the FX input | **EMPIRICAL, no firmware word** | the clips of this note |
| Rotary / Leslie, amp, FX, reverb | native or firmware ports, program dependent | mixed | the `score` column |

What this note adds to the table is the last block: the `K` row is the only stage not tied to a firmware word, and the whole gap between lane and clip is in it (finding 1).

## 3. Per clip (default, `chain`, `legacy`; RMS delta dB / score)

Video 0 = Part A (video-confirmed notes), video 1 = second video (Transkun notes: a piano transcriber on organ audio, so the note set is approximate).

| Clip | Engine | default | chain | legacy |
|---|---|---|---|---|
| organ_b3 (A:14) | B3 | -2.8 / 7.40 | -13.4 / 3.27 | -9.4 / 4.15 |
| organ_vox (A:84) | Vox | +0.7 / 2.89 | -6.0 / 2.94 | -8.0 / 2.95 |
| organ_pipe (A:38) | Pipe2 + synth | +1.4 / 2.19 | -3.8 / 2.45 | +8.2 / 4.57 |
| fx_amp (A:64) | Farfisa | -0.8 / 3.23 | -0.8 / 3.23 | -0.8 / 3.23 |
| fx_reverb (Old Forest) | B3 + spring | -0.5 / 4.47 | -7.0 / 3.69 | -6.2 / 3.59 |
| zq_b3_chords | B3 | -9.4 / 3.64 | -18.9 / 5.60 | -15.3 / 4.90 |
| zq_b3_jazz | B3 | -7.6 / 10.43 | -18.1 / 12.12 | -16.1 / 11.67 |
| zq_b3_shade | B3 | -0.7 / 7.27 | -10.8 / 9.99 | -8.9 / 9.43 |
| zq_b3_oldforest | B3 | -6.0 / 5.74 | -12.6 / 7.42 | -11.8 / 7.06 |
| zq_vox | Vox | -6.8 / 8.44 | -13.5 / 8.47 | -15.5 / 8.48 |
| **Mean** | | **-3.3 (abs 3.7) / 5.57** | **-10.5 abs / 5.92** | **-10.0 abs / 6.00** |

`chain` improves the score of two Part A clips (B3 7.40 to 3.27, Old Forest 4.47 to 3.69; the B3 shape gain of the audit) and worsens the other three Part A clips slightly and all five of the second video, up to +2.72 (Shade). The B3 shape gain of the audit comes with a level the clips contradict, which is why the score rule alone would have let `chain` through on Part A (mean 4.04 to 3.12 on the five clips).

## 4. The balance against the piano (the video gain cancels)

The upload gain of each video is unknown, and the piano default is +4.6 to +9.6 dB over its clips in Part A and -6.2 to -11.1 dB under them in the second video: the two videos differ by 16 dB in level. Organ minus piano of the **same** video does not carry it:

| Video | Piano default RMS delta (mean, n) | Organ default (mean) | Organ minus piano, default | `chain` | `legacy` |
|---|---|---|---|---|---|
| Part A | +7.8 (6 clips) | -0.4 | **-8.2** | -14.0 | -11.1 |
| Second video | -8.2 (6 clips) | -6.1 (B3 x4, Vox) | **+2.1** | -6.6 | -5.3 |

Read as "native organ relative to the piano minus hardware organ relative to the piano": 0 is a match. The default is off by -8.2 and +2.1 dB, the average of the two videos is -3 dB with a spread of 10 dB between the videos (the notes differ: video-confirmed against Transkun on organ audio, and the piano level of both is itself being re-fitted in the `piano-level-fw` session). `chain` is worse in both videos, by 5.8 and 4.5 dB. No single shift of the organ improves both, so there is nothing the data fits that is better than the fitted `K`. The conflict of [organ-piano-balance](organ-piano-balance.md) (the firmware lane says +12.7 dB over) is not a contradiction of this: it uses the lane, which lacks the term of finding 1.

## 5. Velocity

| Engine | Default render, note 60, velocity 40 against 127 | Firmware |
|---|---|---|
| B3 (Chords n Solo) | 0.00 dB | no velocity (VERIFIED, 54 messages identical) |
| Vox (Vintage Vox J3) | 0.00 dB | no velocity (VERIFIED, 4 messages) |
| Pipe2 + synth (Space Drama II) | 0.09 dB (the synth section) | Pipe1 no velocity (VERIFIED, 27 messages); Pipe2 not run |
| Farfisa (Tiny Transistor) | 0.00 dB | Farfisa not run (6 messages per key) |

The native Farfisa processor takes `1/48 x velocity gain` at its key words, but the default render does not use that stage (it is opt-in, `--farfisa-processor`), so the default ignores velocity too. If a later capture of the Farfisa key-down (and the Pipe2 one) shows a velocity word, the processor weights are where it belongs; nothing in the default changes today.

## 6. Reproduce

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-organlevel'
cargo +1.100.0 build --release -p nord-core --bin ns4
cd tools
# spec: the organ segments of emu_vs_hw_segments.json (organ_b3, organ_vox, organ_pipe, fx_amp,
# fx_reverb) and of ref_video_z0uqu_segments.json (zq_b3_*, zq_vox), each with the variants
# default, --organ-level legacy, --organ-level chain; the piano segments with default
uv run --with numpy --with scipy python emu_vs_hw.py --video PART_A.webm --backup NS4B --ns4 NS4 `
  --spec specA.json --workdir WORK --confirmed-only --out resA.json
uv run --with numpy --with scipy python emu_vs_hw.py --video z0UQuhlwkWI.mkv --backup NS4B --ns4 NS4 `
  --spec specB.json --workdir WORK --events-from piano_events_z0UQuhlwkWI.json --out resB.json
uv run python organ_level_guard.py --organ resA.json --organ resB.json `
  --piano resAp.json --piano resBp.json --candidate chain --json guard_chain.json
```

The second video needs the muxed `.mkv` (the `.webm` has no video track, the `.mp4` no audio).

## Implications

The default organ level stays. A flip needs a level that passes the three rules of `tools/organ_level_guard.py` on the organ clips and does not worsen the organ minus piano balance in either video; `chain` and `legacy` pass none. The firmware-faithful chain is the right lane and the wrong recording level, because the term between them is in a stage the LLE does not run. The organ must keep ignoring velocity.

## Follow-ups

1. Re-run the guard after the piano level path (`piano-level-fw`) and host-rate (`host-rate-class`) sessions merge: the piano side of the balance moves, and with it the video-0 / video-1 spread.
2. An organ-only or piano-only hardware clip of one preset (the question of [organ-piano-balance](organ-piano-balance.md) s6) would replace the two-video balance by a direct measurement.
3. Pipe2 and Farfisa key-down capture with a velocity sweep (extends [keydown-zones](keydown-zones.md) s4 to all five models).
4. Farfisa: why the level law does not reach its bus (still untraced; no audible consequence on the one clip).
5. `--organ-fx off` does not exist in this build (the variant ran as the default); the per-stage ablation of Leslie, amp and reverb against the clips needs program edits as in `emu_vs_hw_*` specs with `edits`.
