# Dettato as a note source for the hardware reference clips, against Transkun

- **Checked:** 2026-12-18
- **Sources (local, never committed):** Dettato 2.0.1, `https://github.com/kobimusic/dettato` commit `097b0bd3061ff367e36d4f9a1b9970aa0a62ae1a` (tag `v2.0.1`), Apache-2.0 code; weights Apache-2.0 from `huggingface.co/kobimusic` (revisions and SHA-256 in s2); clips cut from the git-ignored `.reference/ref-video-z0uqu/z0UQuhlwkWI.webm` (Muziekbundel Bank A demo, see [ref-video-z0uqu](ref-video-z0uqu.md)); Transkun 2.0.1 stream [data/piano_events_z0UQuhlwkWI.json](data/piano_events_z0UQuhlwkWI.json); `tools/emu_vs_hw.py --events-from`; `ns4 render-patch` (release, this branch, toolchain 1.100.0); `Nord Stage 4 Factory Restore RevK v1.66.ns4b`. Numbers only in [data/dettato_trial_results.json](data/dettato_trial_results.json) and the note lists [data/dettato_events_z0UQuhlwkWI.json](data/dettato_events_z0UQuhlwkWI.json) (1,423 events, 286 of them drum hits; no audio, MIDI or weights are committed). Issue: none.
- **Question:** can Dettato (multi-instrument audio to MIDI, 20M parameters) replace or complement Transkun (piano only) as the note source of `emu_vs_hw.py` on clips with organ, synth and drums, and does it assign the notes to plausible tracks?

Tags per `.agents/rules/provenance-in-code.md`. Nothing in the emulator, no default and no audio changed (D22); no code was added (the adoption rule below was not met).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Not a drop-in replacement.** Against the only ground truth (the 87 fingertip-confirmed Boxxx notes, 06:05 for 30 s) Dettato scores **lower** onset F1 than Transkun with pitch at 50 ms: **0.077 against 0.140** (precision 0.067 against 0.141, recall 0.092 against 0.138). Without the pitch match it is a tie (0.193 against 0.209 at 50 ms, 0.348 against 0.407 at 100 ms) | MEASURED (one 30 s clip, 87 reference notes) |
| 2 | **The ground truth under-counts, so precision is a floor for both.** The 87 notes are the audio detections that the fingertip detector confirmed, out of 447 detected (s4.2 of [ref-video-z0uqu](ref-video-z0uqu.md)); a correct note that nobody confirmed counts as a false positive. The ranking is still fair (same reference, same tolerance), the absolute values are not | MEASURED |
| 3 | **Render score (`emu_vs_hw.py` gap score, lower is better, 14 clips, default variant, each source replaying its own velocities): Dettato mean 5.13 (median 4.91), Transkun mean 5.43 (median 4.99); Dettato lower on 7 of 14.** With both sources at one uniform velocity (88): Dettato mean **4.61** (median 3.26), Transkun **5.02** (median 3.56), Dettato lower on 8 of 14. The edge is small and clip-dependent | MEASURED |
| 4 | **Where it wins and loses (organ and synth clips, where own velocity and uniform velocity give the same score, so the difference is the note set):** Vintage Vox J3 **8.44 to 1.40**, B3 Shade 7.27 to 5.01, B3 Jazz Split 10.43 to 8.88; but B3 Chords n Solo 3.64 to 6.11, B3 Old Forest 5.74 to 7.51, Dual Gates 13.01 to 15.37. Piano clips at uniform velocity differ by 0.05 to 0.75 (three each way) | MEASURED |
| 5 | **Dettato velocities are almost flat and high**: 1,137 pitched notes, most between 105 and 120 (the six most common values are 112 to 117), range 20 to 120, standard deviation 19.7; per-clip mean 79 to 114 against 39 to 80 for Transkun. Replaying them raises the emulator level by 7 to 13 dB on the six piano clips against the Transkun replay (RMS delta against the hardware moves from -6 to -11 dB to -1 to +4 dB), which is why the piano scores in finding 3 move with the velocity source and not only with the notes. The uniform-velocity rows control for that | MEASURED |
| 6 | **Track attribution is right for pianos and for two of five organ clips.** Six of six piano clips: one `piano` track, no stray tracks. Organ-only programs (`section_enable_i` = 4 in the program file): B3 Shade 71 of 71 notes `organ`, Vox 45 of 45 `organ`, B3 Chords 109 `organ` and 41 `electric piano` (27 % in a track the program does not enable), B3 Jazz Split 35 of 35 `electric piano` (scene II of that program enables all three sections, which scene sounded in the clip was not checked), B3 Old Forest 56 of 56 `synth lead` (scene I enables organ and synth, no `organ` track found). Dual Gates `synth lead`, as the program. A:11 (organ, piano and synth all enabled): one `piano` track of 57 notes, no organ and no synth track. Transkun makes no instrument claim: every note is a piano note by construction, 100 % of the notes of the eight non-piano clips | MEASURED (labels); plausibility ASSUMED from the program's enabled sections |
| 7 | **Dettato writes drum hits where the kick is a synth.** On Boxxx it found 286 hits in 30 s (9.5 per second) in a `Drums` track, on no other clip. The program has no drum sample (the kick is the layer A ladder, [ref-video-z0uqu](ref-video-z0uqu.md) s4), so these are the arpeggiated kick and hat layers; whether the hits are at the right times was not measured | MEASURED (count); reading ASSUMED |
| 8 | **Note counts on organ clips are closer to a player's note set.** Transkun re-triggers a held organ key under the Leslie (B3 Chords n Solo 393 notes in 33 s); Dettato gives 150. The Vox octave: Dettato and Transkun agree on onset time (F1 0.805 without pitch at 50 ms) but not on pitch (0.026 with pitch), so one of them is an octave off on that clip; the render score (1.40 against 8.44) points at Dettato, which is a spectral argument and not a note truth | MEASURED (counts); octave reading HYPOTHESIS |
| 9 | **Cost on CPU (no GPU used; torch 2.8.0 CPU build): 2 to 4.6 times real time** (A:28 Boxxx 30 s in 138 s with the machine idle, A:21 White Grand 25 s in 57 s; A:23 Pearl Upright, 13 s in 124 s, ran while a Rust build used the cores and is not representative). The README quotes 87 s for a 15 s clip on a laptop CPU | MEASURED (one machine) |

**Verdict:** do not adopt as the default note source and do not add `--events-from dettato:` (the task's rule: only if Dettato wins; it does not on the reference, and on the render score it is a mixed result). Keep it as a **second opinion for organ and mixed clips** (Vox, B3 Shade, A:11), cross-checked against the other source; `--events-from <path>` already replays any converted stream, so no tool change is needed to repeat this.

## 2. Install (isolated, pinned)

| Item | Value |
|---|---|
| Location | `.reference/dettato-trial/` (git-ignored): `repo/` (clone, never executed), `venv/` (own venv, CPython 3.12, `uv`), `weights/`, `clips/`, `out/`, `work/` |
| Package | `dettato==2.0.1` from PyPI (the same version as the clone's `pyproject.toml`), `torch==2.8.0` CPU wheel, numpy 2.5.5, scipy 1.18.1, soundfile 0.14.0, soxr 1.2.0, pretty_midi 0.2.11.post0, huggingface_hub, safetensors 0.8.0 |
| Weights (Apache-2.0 per the model cards, `DETTATO_WEIGHTS` offline folder, `HF_HUB_OFFLINE=1`) | `dettato` rev `a0d1e354d282c4ed458b83b287065587979b053e`, `model.safetensors` 61,227,952 B, SHA-256 `696d22c5341c6e3df1bdb5670cb7945b65aa36f06811dfa5dfe73dc06cd53be5`; `dettato-evidence` rev `5633f28ee330a48bc31bdd3f9f98bb1a71206141`, 19,731,388 B, `25f06767a6ad72a9d409701b11ae500bd54622b3d7ddde8dd51152a148a3833a`; `dettato-grouper` rev `5a94cea2329f53228d7bcf1fd6a9f8d9778cc75b`, 11,603,972 B, `4d46f18dc59201d4392b5ee31a3e0640ea89268cf1fa7b8b087dcd910193e07c`; `dettato-drums` rev `97801f2328e32e4c87b12586aa81121f62cacacb`, 20,195,244 B, `fbdf6243f721dc2e445270671a9361104028d331b6b9d4641ce24102cdef9613` |
| Entry point | only the documented CLI: `dettato clip.wav -o out --device cpu` (writes `out/<name>.mid` and `.json`) |
| Handling | downloaded files treated as data; the clone was not run; the MIDI was read with a parser written for this trial (stdlib, `python -I`), nothing was executed from the weights |
| Licence note | the model README says some of the grouper and drum training sets carry non-commercial terms; this repository is non-commercial and commits only note lists |

## 3. Method

1. **Clips**: the 14 `emu_vs_hw` segments of [ref_video_z0uqu_segments.json](data/ref_video_z0uqu_segments.json) (13 clips of [ref-video-z0uqu](ref-video-z0uqu.md) s3 plus A:11 at 2 s for 16 s; the three `zq_boxxx_*` investigation segments share the Boxxx window) cut with `ffmpeg -ss AT -t DUR -ac 1 -ar 44100` from the `.webm` audio.
2. **Dettato** on each clip, CPU. MIDI parsed per track (name, channel, program; channel 9 is the drum track); times shifted by the clip start to video seconds. Pitched notes of every track are replayed, drum hits are not.
3. **Boxxx onset F1**: reference = the 87 notes of [events_z0uqu_boxxx_video_confirmed.json](data/events_z0uqu_boxxx_video_confirmed.json); estimate = Transkun notes of the stream in 365 to 395 s, or Dettato's pitched notes; one-to-one greedy match inside the tolerance, with and without the pitch.
4. **Agreement** on clips without ground truth: onset F1 of Dettato against Transkun (the first as the estimate, the second as the reference, so it is symmetric only in F1).
5. **Render score**: `tools/emu_vs_hw.py --only <seg> --events-from <stream>` with the **default** variant only, once with `transkun` and once with the converted Dettato stream, then again with `velocity 88` on the default variant (the replay then drops per-note velocities, `emu_events.variant_events`). The Transkun numbers reproduce the committed [ref_video_z0uqu_results.json](data/ref_video_z0uqu_results.json) values to the digit (4.55, 1.50, 2.72, 5.76, 2.79, 1.73, 3.64, 10.43, 7.27, 5.74, 8.44, 13.01, 5.43).

## 4. Boxxx against the 87 confirmed notes (30 s, tolerance 50 ms and 100 ms)

| Source | Notes | Match | tol | TP | Precision | Recall | F1 |
|---|---|---|---|---|---|---|---|
| Transkun | 85 | with pitch | 50 ms | 12 | 0.141 | 0.138 | **0.140** |
| Dettato | 120 | with pitch | 50 ms | 8 | 0.067 | 0.092 | 0.077 |
| Transkun | 85 | without pitch | 50 ms | 18 | 0.212 | 0.207 | 0.209 |
| Dettato | 120 | without pitch | 50 ms | 20 | 0.167 | 0.230 | 0.193 |
| Transkun | 85 | with pitch | 100 ms | 24 | 0.282 | 0.276 | 0.279 |
| Dettato | 120 | with pitch | 100 ms | 20 | 0.167 | 0.230 | 0.193 |
| Transkun | 85 | without pitch | 100 ms | 35 | 0.412 | 0.402 | 0.407 |
| Dettato | 120 | without pitch | 100 ms | 36 | 0.300 | 0.414 | 0.348 |

Both are weak because the reference is a subset (finding 2) and the notes are arpeggiator output with short, dense onsets. A global time shift of the estimate changes little and not the ranking: the best shift in -0.30 to +0.30 s at 50 ms gives Transkun 0.221 (-0.04 s) and Dettato 0.203 (-0.06 s) with pitch, 0.372 and 0.348 without. Dettato has the higher recall without pitch and the lowest precision (it writes 120 pitched notes against 85).

## 5. Per clip: agreement, tracks and render score

Agreement is the onset F1 of Dettato against Transkun with pitch at 50 ms (`pitchless` in brackets). Scores: emulator against hardware, lower is better; "own vel" replays each source's velocities, "vel 88" uses one velocity for both (on the B3 Chords, Jazz, Shade, Vox and Dual Gates clips the two columns are equal to the digit, B3 Old Forest and Boxxx differ by at most 0.1 and 1.1, so velocity does not change those renders in this build). Explained, MEASURED from the decoded programs (`ns4 backup --extract`, `convert --to-json`): the organ ignores velocity (manual p.56, `engine/organ_trigger.rs`), and the synth layers of Dual Gates have `amp_velocity` 0, `filter_velocity` false and `osc_env_velocity` false (Boxxx too, but its `section_enable_i` 3 adds the piano, which is velocity-sensitive, hence its 0.1 to 1.1 differences; A:11 differs for the same reason). B3 Old Forest differs by at most 0.1 because its scene I also enables a synth layer with `amp_velocity` 2. Not a render bug: velocity can only matter on piano clips and on synth programs with a velocity setting on.

| Clip | Notes Transkun / Dettato | Dettato tracks | Agreement | Score own vel T / D | Score vel 88 T / D |
|---|---|---|---|---|---|
| A:13 Felt Upright | 98 / 94 | piano 94 | 0.969 (0.979) | 4.55 / 5.22 | 2.78 / 3.53 |
| A:21 White Grand | 50 / 50 | piano 50 | 1.000 | 1.50 / 2.14 | 0.93 / 0.98 |
| A:23 Pearl Upright | 46 / 45 | piano 45 | 0.989 | 2.72 / 2.13 | 1.98 / 1.59 |
| A:51 Midnight Upright | 47 / 48 | piano 48 | 0.989 | 5.76 / 3.56 | 3.04 / 2.90 |
| A:61 Velvet Grand | 82 / 80 | piano 80 | 0.988 | 2.79 / 3.58 | 1.18 / 1.23 |
| A:63 Shimmer Upright | 118 / 129 | piano 129 | 0.947 | 1.73 / 5.36 | 2.92 / 2.74 |
| A:14 B3 Chords n Solo | 393 / 150 | organ 109, electric piano 41 | 0.151 (0.339) | 3.64 / 6.11 | same |
| A:24 B3 Jazz Split | 60 / 35 | electric piano 35 | 0.358 (0.463) | 10.43 / 8.88 | same |
| A:54 B3 Shade | 90 / 71 | organ 71 | 0.224 (0.447) | 7.27 / 5.01 | same |
| A:74 B3 Old Forest | 95 / 56 | synth lead 56 | 0.318 (0.530) | 5.74 / 7.41 | 5.73 / 7.51 |
| A:84 Vintage Vox J3 | 32 / 45 | organ 45 | 0.026 (0.805) | 8.44 / **1.40** | same |
| A:17 Dual Gates | 81 / 157 | synth lead 157 | 0.563 (0.622) | 13.01 / 15.37 | same |
| A:28 Boxxx | 85 / 120 | electric piano 120, drums 286 | 0.761 (0.771) | 5.43 / 4.81 | 5.40 / 4.32 |
| A:11 Palette | 59 / 57 | piano 57 | 0.897 | 2.98 / **0.80** | 3.48 / 2.99 |
| **Mean of 14** | | | | 5.43 / 5.13 | 5.02 / 4.61 |
| **Median of 14** | | | | 4.99 / 4.91 | 3.56 / 3.26 |

Reading (MEASURED for the numbers, the cause of each difference is HYPOTHESIS):

- **Pianos**: the two transcribers agree (F1 0.95 to 1.00 on all six); score differences there come from the velocity source (finding 5) and from a few notes. This is the case Transkun was built for, and Dettato gives the same notes.
- **Organs**: the F1 against Transkun is low because Transkun re-triggers held keys and Dettato does not, and on Vox they differ by pitch; which set is the player's needs ground truth (OQ60). The score can be reached with the wrong notes (the band deltas are relative spectra), so the Vox improvement is a lead and not a proof.
- **A:11**: Dettato found only a piano track although organ, piano and synth are enabled, yet its replay scored 0.80 against 2.98 at its own velocities; at uniform velocity the gap is 2.99 against 3.48. Most of the A:11 difference is velocity, not notes.
- **Dual Gates and Boxxx**: both sources are arpeggiator input, not the keys played ([ref-video-z0uqu](ref-video-z0uqu.md) s5); Dettato writes about twice the notes (157 against 81 on Dual Gates).

## 6. Measured against hypothesis

| Claim | Status |
|---|---|
| Dettato onset F1 against the 87 confirmed Boxxx notes is below Transkun's with pitch | MEASURED, one clip |
| Dettato velocities are flat and high | MEASURED (1,137 notes) |
| The Dettato render score is lower than Transkun's on the 14 clips by 0.3 to 0.4 on average | MEASURED; the difference is within the clip-to-clip spread (clip scores range from 0.80 to 15.37) and Dettato is lower on 7 and 8 of 14, so no significance claim |
| Dettato's Vox pitch (an octave away from Transkun) is the right one | HYPOTHESIS (spectral score only) |
| Its tracks are plausible on organ clips | MEASURED labels; plausibility ASSUMED from `section_enable_i`/`ii` of the program files (`ns4 backup --extract` and `convert --to-json`), the scene sounding in each clip was not read |
| The 286 Boxxx drum hits are the synth kick and hat | HYPOTHESIS (not aligned to the audio) |

## 7. Implications

1. For `emu_vs_hw.py` nothing changes: Transkun stays the default stream, and any clip with organ or synth content is already flagged as spectral evidence and not a replay ([ref-video-z0uqu](ref-video-z0uqu.md) s5).
2. For organ and mixed clips a Dettato stream is a useful **second source**: it removes the Leslie re-triggers, labels the instrument, and on Vox and A:11 it moves the score a lot. A claim about an organ gap should be run with both sources (and `--merge-gap 0.3` for Transkun) and reported as a range.
3. The velocity source decides the piano score by up to 3.6 points (Shimmer 1.73 against 5.36 at own velocity, 2.92 against 2.74 at uniform). Compare two note sources only at uniform velocity or after mapping Dettato's velocities (a rank or level map to the Transkun scale was not tried).
4. Dettato cannot give a ground truth by itself: nothing in the hardware clips is labelled except the 87 Boxxx notes.

## 8. Follow-ups

- Ground truth for an organ clip and a synth clip: fingertip-confirmed keys for a B3 and the Vox passage (`video_ref.py notes`), or a hardware MIDI-out take; then recompute F1 per engine (OQ60).
- Map Dettato velocities to the Transkun scale (or to a fixed curve) and repeat the piano rows, to separate note effects from velocity effects.
- Align the 286 Boxxx drum hits with the hardware envelope in the 20 to 120 Hz and 7 kHz bands to see whether they are the kick and hat.
- If a per-engine choice is adopted later (Dettato for organ and mixed, Transkun for piano), add `--events-from dettato:<dir>` with the MIDI converter as a tool with tests; the throwaway converter used here is about 70 lines on top of `midi_events.read_vlq` and `tick_seconds`, and the committed [dettato_events_z0UQuhlwkWI.json](data/dettato_events_z0UQuhlwkWI.json) is already in the replay format (extra `clip`, `track`, `drum` keys, drum events must be filtered).
- The pitch octave on Vox, and why B3 Jazz Split and B3 Old Forest got `electric piano` and `synth lead` tracks (scene or timbre).
- The ByteDance transcriber (a piano model like Transkun, so no new coverage for organ and synth) is still deferred; this trial covers the multi-instrument case.

## 9. Reproduce

```powershell
# run from the repository root; everything below lives in the git-ignored .reference/dettato-trial
$T = ".reference/dettato-trial"
uv venv --python 3.12 "$T/venv"
$env:VIRTUAL_ENV = "$T/venv"
uv pip install --index-url https://download.pytorch.org/whl/cpu --extra-index-url https://pypi.org/simple "torch==2.8.0"
uv pip install "dettato==2.0.1"
# weights: huggingface_hub.snapshot_download of the four kobimusic repos at the revisions of s2 into $T/weights
$env:DETTATO_WEIGHTS = "$T/weights"; $env:HF_HUB_OFFLINE = "1"
ffmpeg -ss 365 -t 30 -i .reference/ref-video-z0uqu/z0UQuhlwkWI.webm -vn -ac 1 -ar 44100 "$T/clips/zq_boxxx.wav"
& "$T/venv/Scripts/dettato.exe" "$T/clips/zq_boxxx.wav" -o "$T/out" --device cpu
# convert out/zq_boxxx.mid to a stream (times + clip start) or use data/dettato_events_z0UQuhlwkWI.json, then:
python tools/emu_vs_hw.py --video .reference/ref-video-z0uqu/z0UQuhlwkWI.mkv `
  --backup ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --ns4 target/release/ns4.exe `
  --spec <spec with the default variant only> --workdir W --only zq_vox --events-from <stream.json> --out r.json
```
