# Video key-state detector: measuring it, and what improved it

Checked: 2026-12-21. Sources: `tools/key_vision.py`, `tools/video_ref.py` (`detect_played_notes`, `video_support`), `tools/audio_notes.py`, the two local clips (`z0UQuhlwkWI`, 1080p, via `.reference/ref-video-z0uqu/z0UQuhlwkWI.mkv`; `_zksT69H30c`, 4K AV1, `.reference/NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm`; both git-ignored, treated as untrusted data, read with `uv run python -I`), [piano-transcription](piano-transcription.md) s5, [ref-video-z0uqu](ref-video-z0uqu.md) s4.2, [dettato-trial](dettato-trial.md), [organ-template-transcription](organ-template-transcription.md) s2.5, [data/key_truth.json](data/key_truth.json), [data/key_eval_results.json](data/key_eval_results.json). Bean `ns4-vkd7`, decision D378.

Question: how good is the video note detector (fingertips over keys, 4 fps, +-1 semitone, support >= 0.30), which changes make it better, and what is the plan to get correct notes for any hardware clip, including new videos?

## 1. Truth set (EMPIRICAL, derived numbers only)

[data/key_truth.json](data/key_truth.json): 58 notes in 3 windows of 2 videos, each window listing every note of a MIDI range:

| Window | Video | Span | MIDI range | Notes | Geometry |
|---|---|---|---|---|---|
| `z_arp_687` | `z0UQuhlwkWI` | 687.2 to 700.0 s | 60..96 | 37 | `ha88_overhead` |
| `z_run_410` | `z0UQuhlwkWI` | 410.0 to 412.3 s | 52..80 | 6 | `ha88_overhead` |
| `p_melody_1652` | `_zksT69H30c` | 1652.2 to 1665.2 s | 56..84 | 15 | `compact73_overhead` |

Method and limits, stated plainly: pitches come from the Transkun events (`piano_events_<video>.json`); I checked each window by frame inspection (key overlay drawn on 5 to 8 sampled frames per window, 5 fps contact sheets around 410 s and 687 s) and kept a note when a finger lay on its key or within +-1 key at the onset. Left-hand notes and notes whose finger could not be placed are outside the MIDI range. A top-down view cannot show which of three adjacent fingers presses (the fingertip of the pressing finger sits on the key within about one key), so the labels carry about one key and 0.2 s of noise. Absolute precision and recall are bounded by that; the numbers compare variants on the same set. The truth is not independent of Transkun for pitch: it measures how well the video check separates audio events that match a verified note from those that do not. `p_melody_1652` was labelled from the overhead scene only: `_zksT69H30c` also has a front-camera scene (365 s) where the shipped crop does not hold.

Scoring (`tools/key_truth.py`): events of a window (onset inside, pitch in range) are matched one to one to truth notes (smallest onset gap first, |onset gap| <= 0.25 s); precision, recall and onset error at 0 and +-1 semitone for all audio events and for the confirmed ones; `keeps` = confirmed true events / true audio events, `rejects` = false audio events left unconfirmed / false audio events.

## 2. Baseline and variants (EMPIRICAL: local clips of this session; only the MediaPipe row is rescorable from committed data, see s6)

```powershell
uv run python -I tools/key_eval.py <variant> --json out.json     # variants: baseline baseline_geo onset30 onset30_geo baseline_auto onset30_auto press30_geo
```

`baseline` is the shipped rule: I checked it against `video_ref.detect_played_notes` on `z_run_410` (34 events) and `z_arp_687` (59 events): identical events and `confirmed` flags, support differs by at most 0.005 (rounding). The audio events themselves (all 46 in the labelled ranges) are the same in every row, so only the video side changes.

| Variant | confirmed events | tp (+-1) | precision +-1 | recall +-1 | precision / recall at 0 | keeps / rejects (+-1) |
|---|---|---|---|---|---|---|
| audio only (no video check) | 46 | 29 | 0.630 | 0.500 | 0.587 / 0.466 | 1 / 0 |
| `baseline` (shipped: 4 fps, default crop and keys) | 26 | 17 | 0.654 | 0.293 | 0.615 / 0.276 | 0.586 / 0.471 |
| `baseline_geo` (correct per-video geometry) | 33 | 22 | 0.667 | 0.379 | 0.636 / 0.362 | 0.759 / 0.353 |
| `onset30` (30 fps in onset +-0.3 s, default geometry) | 26 | 16 | 0.615 | 0.276 | 0.577 / 0.259 | 0.552 / 0.412 |
| `onset30_geo` | 32 | 22 | 0.688 | 0.379 | 0.656 / 0.362 | 0.759 / 0.412 |
| `baseline_auto` (calibrated per clip) | 31 | 20 | 0.645 | 0.345 | 0.613 / 0.328 | 0.690 / 0.353 |
| `onset30_auto` (single front affine, first version) | 31 | 21 | 0.677 | 0.362 | 0.645 / 0.345 | 0.724 / 0.412 |
| `onset30_auto` (tilted gaps, final) | 32 | 22 | 0.688 | 0.379 | 0.656 / 0.362 | 0.759 / 0.412 |
| `press30_geo` (fingertip support AND key darkens after the onset) | 4 | 4 | 1.000 | 0.069 | 1.000 / 0.069 | 0.138 / 1.0 |

Mean onset error of matched events is 0.09 to 0.10 s in every row (audio onsets; the video does not move them). Per window (`key_eval_results.json`): the audio events match 23 of 37 notes in `z_arp_687`, 5 of 6 in `z_run_410` and **1 of 15 in `p_melody_1652`** (13 events): there the audio transcriber, not the video, caps recall, and a detector that only confirms audio events cannot recover it.

## 3. Findings

1. **The shipped geometry does not fit the second video (EMPIRICAL).** `z0UQuhlwkWI` is an HA88 at 1080p with both ends cut: 7 black-key pairs C#1..C#7 span 292 px per octave (white key 41.7 px), the shipped table assumes 43 white keys in 1651 px (38.4 px). Using the right table (`baseline_geo`) raises recall from 0.293 to 0.379 and keeps 0.586 to 0.759 of the true events. The note lists built before this (`events_z0uqu_*_video_confirmed.json`) used the wrong table.
2. **The legacy key table mislabels every B (VERIFIED, test `test_geometry_presets_cover_both_keyboards`).** `_WHITE_STEPS = (1, 2, 2, 1, 2, 2, 2)` should be `(1, 2, 2, 2, 1, 2, 2)`: after each A the table labels the next white key 34 instead of 35 and puts a black key between B and C. +-1 tolerance hides it; at tolerance 0 B and A# fail. Not fixed in `build_keys` (the baseline must stay reproducible); the new `Geometry` presets use pitch classes.
3. **Camera drift inside one video (EMPIRICAL, `key_calibrate` on the local clips).** The hand-measured C#1 sat at x = 52 px at 365 s; the calibrated fit finds it at about 40 px at 410 to 700 s (octave 295.4 px against 292), so a once-per-video hand measurement is not enough: calibrate per clip.
4. **Onset-window sampling does nothing measurable.** `onset30` against `baseline` and `onset30_geo` against `baseline_geo`: the same true positives (22 and 22; 16 and 17), precision within 0.03. The audio onset is not the limit; whether a fingertip is near the key says little about a press.
5. **A brightness-change press cue is too weak here (EMPIRICAL, negative).** Per key, mean luminance of the non-skin pixels in its region, 0.02..0.18 s after the onset minus 0.20..0.04 s before (`key_press.press_delta`). Separation of the true key from keys within +-4 semitones: AUC 0.77 (3 vs 27 keys, `z_run_410`), 0.52 (19 vs 239, `z_arp_687`; chance). As a hard gate (darkening by >= 1 grey level, ASSUMED threshold) it keeps 4 of 29 true events. At 1080p and with video compression the sinking key is below the noise; kept as a documented negative result, not wired into any default.
6. **Automatic calibration matches the hand fit where the hand fit is right (EMPIRICAL, local clips; the synthetic-image tests are VERIFIED).** On `_zksT69H30c` (`p_melody_1652` clip) the fit gives C-left within 0.7 px of the hand value (-36.5 against -37.2 px of 1920) and white key 42.82 against 42.60 px (0.5 %); on `z0UQuhlwkWI` it finds 7 pairs, anchor C#1 = 25, octave 295.4 px (rms 1.7 px of the black-key centres), and a front-gap affine (scale 1.008). The owner reported a drawn white-key edge sitting right of the real gap at the key front; the measured front shift against the black-key fit is 4 to 16 px, which the affine now absorbs (overlay check on a 410 s frame: calibrated edges on the gaps, hand-measured ones left of them). Scored, `baseline_auto` (0.645 / 0.345) is within one note of the hand geometry (`baseline_geo` 0.667 / 0.379): equal within label noise, and it needs no hand work, which is the point for new videos. **Tilted gaps (owner remark, 2026-12-21):** the gaps between white keys are not vertical (perspective), so one shift per image is not enough. The calibration now fits the gap positions in an upper and a lower band below the black keys and interpolates scale and shift linearly in y (`Geometry.front_warp`, `key_vision.unwarp_x`, applied to fingertip points below the black keys). Fitted tilt on the z0UQ clips: scale 1.0056 to 1.0096 and shift -0.0082 to -0.0094 of the width between the bands, about 2 to 5 px of tilt over the 48 px between bands (test `test_calibrate_fits_tilted_gaps` recovers an 8 px synthetic tilt). `onset30_auto` goes from 0.677 / 0.362 to 0.688 / 0.379 (equal to the hand geometry); the gap fit still has 5 to 8 px rms (fingers over some gaps), so a robust per-boundary line fit is the next step. The model anchor needs the 6 (Compact) or 7 (HA88) complete C#-D# pairs; with fewer it returns `None` and callers use the preset (no silent guess).
7. **`video_ref` has two scenes (`_zksT69H30c`).** The 365 s scene is a front camera at an angle; the overhead scene (1490 s, 1652 s) fits the crop. Calibration must run per scene.

## 4. Cross-check design (design only; nothing here edits `tools/template_transcribe.py`)

Goal: every note of a clip has a pitch from the sound and a physical key from the picture, and the two agree.

1. **Pitch proposals** (audio): `audio_notes.transcribe` events, Transkun events, and the spectral template notes of the `synth-template-transcribe` session (`tools/template_transcribe.py`, expected to emit events with `midi`, `onset_s`, `offset_s` like `NoteEvent.to_dict`; the interface this design relies on, to be confirmed with that session before merging anything that imports it).
2. **Key evidence** (video): per clip, `key_calibrate.calibrate` (fall back to the preset), then per frame the fingertip key set and the hand footprint (`covered_keys`), sampled at 30 fps around each proposal.
3. **Decision per proposal**: accept when a fingertip lies within +-1 key (`onset_support >= 0.30`); upgrade to tolerance 0 only when exactly one finger is within +-1 key and the proposals of the other sources agree; otherwise `uncertain` (kept in the event file with `video_support`, not dropped).
4. **Video proposes pitches** only where no source proposes any: a stable fingertip over a key for >= 0.3 s with a loud onset in the clip and no audio note within +-2 semitones becomes a `video_only` candidate; never used to render without review.
5. **Output**: one event list with `sources` (audio, template, video), `video_support`, `status` (confirmed, uncertain, video_only). Replay uses confirmed plus the owner-chosen uncertain set.

Not enough alone: `p_melody_1652` shows the audio sources can miss almost every note (1 of 15), so step 4 matters most for synth and arp clips.

## 5. Calibration protocol for a second judge (not run)

The owner is considering agy/Gemini as a judge of pressed keys. Nothing was sent anywhere. Before it is allowed to label anything:
1. Give it only frames cropped to the keyboard (no panel, no face) for the windows of `key_truth.json`; the truth notes stay hidden.
2. Ask for the set of pressed keys per frame (named MIDI) at the truth onsets; no audio.
3. Score with `key_truth.score_window` against the truth: require precision and recall at tolerance 0 >= the best row of s2 on `z_arp_687` and `z_run_410` and on `p_melody_1652`, plus a control: the same frames 1 s before the onsets must give no notes.
4. Run it twice; require the same set on >= 90 % of frames.
5. Only then use it on new clips, with its output treated as a third source in s4, never as truth. Each file or frame batch needs the owner's OK by name, source and size.

## Implications

- Use per-clip calibrated geometry (`key_calibrate`) instead of the one hand-measured crop; the old confirmed lists for `z0UQuhlwkWI` used a wrong table and should be regenerated before anyone reads them as key truth.
- (Same scope caveat as s6: in-sample, n = 58.) The fingertip rule confirms about 70 to 76 % of true audio events and rejects about 35 to 40 % of false ones: it is a weak filter. It cannot add notes, and the audio side missed 14 of 15 notes in `p_melody_1652`.
- The press cue and onset-window sampling did not help at this resolution; the next gain is the video proposing notes (s4.4) and a better truth.

## Follow-ups

- Regenerate `events_z0uqu_*_video_confirmed.json` with the calibrated geometry and re-read the Boxxx held keys (owner decision which replay to trust).
- Enlarge the truth set to cover the left hand and fast passages with a second labeller; replace the Transkun pitch source by keys read at 60 fps.
- Hands model (MediaPipe Hands) and new videos are deferred until the owner approves each file by name, source and size.
- Fix `_WHITE_STEPS` in `key_vision.build_keys` once the confirmed lists above are regenerated.
- Agree the event schema with `synth-template-transcribe` (s4.1) and wire the `sources` field.

## 6. MediaPipe Hands trial (owner approved 2026-12-21; opt-in, isolated)

Before any download. Package: `mediapipe` 1.5.0 from PyPI (`mediapipe-1.5.0-py3-none-win_amd64.whl`, 33,751,064 bytes, SHA-256 `7e259ee37ddbdfa3acf9f76f45d30ba366c78ac22c31093a0eeaaf05113eada7` as listed by PyPI, source `https://files.pythonhosted.org/packages/b3/e6/6dfe1e42762837831be891206f7a860acb5f6df56c0b911c03d58b6adcbf/mediapipe-1.5.0-py3-none-win_amd64.whl`). It requires absl-py, certifi, numpy, sounddevice, flatbuffers, opencv-contrib-python, matplotlib. Installed with `uv` only into `.reference/mediapipe-trial/venv` (git-ignored, never the project venv, never a repo dependency). The hand-landmark model file is named below once the package shows whether it ships one or needs a separate download (which would be written here, with URL and size, before fetching).

The 1.5.0 wheel ships only the Tasks API and no model file (checked: no `.task`, `.tflite` or `.binarypb` in the installed package). Model to download: `hand_landmarker.task` (HandLandmarker, float16, version 1), source `https://storage.googleapis.com/mediapipe-models/hand_landmarker/hand_landmarker/float16/1/hand_landmarker.task` (the URL of the official MediaPipe Hand Landmarker documentation), 7,819,105 bytes per the server header; saved to `.reference/mediapipe-trial/` and treated as untrusted data (loaded only as model bytes by MediaPipe, nothing from it executed). Installed versions: mediapipe 1.5.0, numpy 2.5.5, opencv-contrib-python 5.1.0.95.

Result of the download: `hand_landmarker.task` is 7,819,105 bytes (equal to the server header), SHA-256 `fbc2a30080c3c557093b5ddfc334698132eb341044ccee322ccf8bcf3607cde1` (`sha256sum`, 2026-12-21). `pillow` was also installed into the same isolated venv (the repo tools import it). Nothing from the model file is executed; the project venv and `pyproject.toml` are unchanged.

Method (EMPIRICAL for the dump, which needs the local clip, the venv and the model; the scoring is VERIFIED from committed data, command below): `.reference/mediapipe-trial/venv/Scripts/python.exe -I tools/key_hands.py dump <window>` decodes the lower 45 % of the frame at 30 fps (`HandLandmarker`, video mode, 2 hands, confidence 0.3), writes the 21 landmarks per hand and frame as derived numbers to `.reference/key_cache/<window>_hands.json`; then `uv run python -I tools/key_eval.py hands30_geo` (the fingertip landmarks, `docs/research/data/key_hands/*_hands.json`, 216 KB, and the audio events, `key_audio/*_audio.json`, are committed as derived numbers, so this row rescored without any clip or model: `test_hands_row_rescores_from_the_committed_derived_data`) (preset geometry) or `hands30_auto` (calibrated) maps the five fingertip landmarks to keys and applies the same onset-window rule as `onset30` (30 fps, onset +-0.3 s, +-1 semitone, support >= 0.30). Only the fingertip source changes against `onset30_geo`.

| Variant | confirmed events | tp (+-1) | precision +-1 | recall +-1 | precision / recall at 0 | keeps / rejects (+-1) |
|---|---|---|---|---|---|---|
| `onset30_geo` (RGB skin mask) | 32 | 22 | 0.688 | 0.379 | 0.656 / 0.362 | 0.759 / 0.412 |
| `hands30_geo` (MediaPipe) | 31 | 27 | **0.871** | **0.466** | **0.806 / 0.431** | **0.931 / 0.765** |
| `hands30_auto` | 31 | 27 | 0.871 | 0.466 | 0.806 / 0.431 | 0.931 / 0.765 |

**Scope of this result: in-sample, n = 58 notes, 3 windows, 2 videos, intervals overlap.** The geometry presets were hand-measured on the same clips, the labels are partly circular (pitches from Transkun; "kept when a finger lay on its key or within +-1 key" was read by eye from the same overlay the fingertip detectors measure), and the confirmed counts are 27 of 31 (MediaPipe) against 22 of 32 (skin mask): Wilson 95 % interval of the precision 0.711 to 0.949 against 0.514 to 0.820, which overlap. Recall at +-1 is 27 of 58 (0.343 to 0.592) against 22 of 58 (0.266 to 0.508). Recall is capped at 0.500 by the audio side: the audio events hold only 29 true positives of 58 at +-1 (0.375 to 0.625), the video check only filters. The gain rests on one window: `z_arp_687` 25 events / 22 true against 19 / 16, `z_run_410` identical (5 of 5 both), `p_melody_1652` 1 / 0 against 9 / 1 (12 wrong events rejected, only 1 of 15 notes matched at all). Hands found: `z_arp_687` two hands in 232 of 414 frames, one in 179, none in 3; `z_run_410` two in 66 of 99, one in 5, none in 28; `p_melody_1652` one hand in 403 of 420 frames (the second hand is often missed). Onset error is unchanged (0.084 s against 0.09 to 0.10 s). Reading, scoped: on these three windows the landmark source confirms fewer wrong audio events than the skin mask with the same rule; whether that holds on other videos, hand positions and fast passages is not shown. It stays opt-in because the set is small (58 notes, three windows, labels placed by eye with the same overlay) and because a second hand is missed in some frames; no default of `video_ref.py notes` changes.

## 7. Leave-one-window-out (D430 to D432; EMPIRICAL labels, VERIFIED rescoring)

```bash
uv run python -I tools/key_lowo.py
```

Committed data only; every fold and rule is in [data/key_lowo_results.json](data/key_lowo_results.json) (`test_committed_results_reproduce_from_committed_data`).

Protocol: 3 folds. A rule is chosen on 2 windows (best F1 at +-1 of the confirmed events, ties to the shipped rule) and scored on the third. Held-out counts are summed over the folds. The fingertip source is the MediaPipe landmarks; the skin-mask rows of s2 need the clips and are not in this protocol.

**n per fold: 37 (`z_arp_687`), 6 (`z_run_410`), 15 (`p_melody_1652`) truth notes. Three windows from two videos is too few for a firm conclusion.** `z_arp_687` and `z_run_410` share a video, camera and player, so their folds are not independent. Not held out: the geometry presets (hand-measured on the scored clips), the choice of MediaPipe over the skin mask, the onset pad of the fixed rule, and the grids (written after s6 was known).

| Family (rules) | Set | tol | Precision (Wilson 95%) | Recall (Wilson 95%) |
|---|---|---|---|---|
| fixed, shipped rule (1) | in-sample = held-out | 0 | 25/31 = 0.806 (0.637 to 0.908) | 25/58 = 0.431 (0.312 to 0.559) |
| | | 1 | 27/31 = 0.871 (0.711 to 0.949) | 27/58 = 0.466 (0.343 to 0.592) |
| threshold (19) | in-sample | 0 | 26/32 = 0.812 (0.647 to 0.911) | 0.448 (0.327 to 0.575) |
| | | 1 | 28/32 = 0.875 (0.719 to 0.950) | 0.483 (0.359 to 0.608) |
| | held-out | 0 | 25/31 = 0.806 (0.637 to 0.908) | 0.431 (0.312 to 0.559) |
| | | 1 | 27/31 = 0.871 (0.711 to 0.949) | 0.466 (0.343 to 0.592) |
| video-weighted (456): pad, neighbour weight, time taper | held-out | 0 | 25/30 = 0.833 (0.664 to 0.927) | 0.431 (0.312 to 0.559) |
| | | 1 | 26/30 = 0.867 (0.703 to 0.947) | 0.448 (0.327 to 0.575) |
| audio mix (76): video with audio strength rank | held-out | 0 | 25/34 = 0.735 (0.569 to 0.854) | 0.431 (0.312 to 0.559) |
| | | 1 | 27/34 = 0.794 (0.632 to 0.897) | 0.466 (0.343 to 0.592) |
| all combined (2280) | held-out | 0 | 25/32 = 0.781 (0.612 to 0.890) | 0.431 (0.312 to 0.559) |
| | | 1 | 26/32 = 0.812 (0.647 to 0.911) | 0.448 (0.327 to 0.575) |

The best in-sample rule of the other three families also scores 28/32 at +-1. Audio only (no video check): 29/46 = 0.630 at +-1, 27/46 = 0.587 at 0.

Per fold at +-1, shipped rule: `z_arp_687` 22/25 = 0.880 (0.700 to 0.958), recall 22/37 = 0.595; `z_run_410` 5/5 (0.566 to 1.000), recall 5/6 = 0.833; `p_melody_1652` 0/1 (0.000 to 0.793), recall 0/15.

Reading:
- **No variant improved on the shipped rule held out.** The in-sample gain (one more true note, threshold 0.15 instead of 0.30) disappears when the fold that holds that note chooses without it. All intervals overlap.
- Mixing in audio strength is worse held out (3 more false events, all in `p_melody_1652`).
- The fixed rule's held-out number equals its in-sample number by construction: nothing is chosen. It is not independent evidence.
- No default changes: `video_ref.py` is untouched, the variants live in `tools/key_rules.py`.

### 7.1 Added windows

The other truth file needs the same schema, new window ids and a `geometry` from `key_vision.GEOMETRIES`. With the clips present:

```bash
uv run python -I tools/key_eval.py baseline_geo --truth extra.json
```

```bash
.reference/mediapipe-trial/venv/Scripts/python.exe -I tools/key_hands.py dump WINDOW_ID --truth extra.json
```

```bash
uv run python -I tools/key_lowo.py --extra-truth extra.json --data-dir .reference/key_cache
```

The first command caches the audio events, the second (once per window) the landmarks. The third reports `external` (rule chosen on the 3 committed windows, scored on the new ones: the strongest test available) and `held-out+extra` (leave-one-out over all windows).

## 8. Per-boundary gap lines (D432; synthetic test only)

`tools/key_gaplines.py` fits one robust (Theil-Sen) line `x(y)` per white-key boundary and maps a fingertip by piecewise-linear interpolation between them. `test_per_boundary_lines_follow_tilt_that_one_affine_cannot` (synthetic tilt that varies across keys, two gaps partly covered): under 0.8 px rms, below the best single affine. **Whether it lowers the 5 to 8 px error of s3.6 on real frames is not measured.** It is opt-in (`key_eval.py hands30_lines`).

Missing to measure it: the frames of the two clips (or, as a committed substitute, the per-slice gap positions of each window's median reference frame) and hand-marked true gap positions to score the pixel error. A 2026-12-21 attempt to download the clips into a cloud container (owner approved) was refused by YouTube's bot check. Where the clips are:

```bash
uv run python -I tools/key_eval.py hands30_auto
```

```bash
uv run python -I tools/key_eval.py hands30_lines
```
