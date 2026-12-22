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

## 9. Held-out truth set (EMPIRICAL labels, derived numbers only)

Checked: 2026-12-21. Question: do the s2 and s6 numbers hold on passages that played no part in choosing the detectors? On these windows recall does and the video filter's precision does not.

### Data and protocol

[data/key_truth_heldout.json](data/key_truth_heldout.json): 61 notes in 5 windows of `z0UQuhlwkWI`, none overlapping a window of `key_truth.json` (test `test_heldout_windows_do_not_overlap_the_in_sample_windows`). `key_truth.json` is unchanged.

| Window | Span (s) | MIDI range | Notes | Passage |
|---|---|---|---|---|
| `ho_left_454` | 453.7 to 466.0 | 38..60 | 26 | left-hand octaves, chords of both hands |
| `ho_mel_642` | 642.5 to 651.6 | 67..75 | 14 | right-hand melody with black keys |
| `ho_left_769` | 769.2 to 774.6 | 43..53 | 4 | left hand |
| `ho_mel_858` | 857.2 to 865.0 | 72..77 | 2 | right-hand held notes |
| `ho_left_1020` | 1020.2 to 1026.0 | 43..59 | 15 | left hand, quick repeats |

Protocol:

1. Windows were chosen from contact sheets and from where the key-back row changes most. This favours passages whose presses can be read.
2. Labels were read by eye from time-slice images: the back row of the keys (y 785..815 of 1080) against a median frame, 30 fps. A depressed white key exposes its neighbour's side face as a thin line; a depressed black key draws one just inside its own width. Hands passing look like wide blobs. A few moments were compared with full frames.
3. No audio and no detector output (skin mask, landmarks, transcriber) was read for these windows before the file was written, and it was not edited after the first detector run.
4. `confidence: medium` (uncertain): black key, faint line, or a tap under 0.2 s. Keys already held at a window start are not listed.

Limits: one labeller (the agent that ran the scoring), one video, one camera. The labelling cue differs from the detectors' cues but has no independent check: a missed press lowers measured precision. In `ho_left_769` (29 audio events, 4 labelled) and `ho_mel_858` (16, 2) nearly all audio events are unmatched. Whether all are transcriber false positives was not checked, because re-reading after seeing the output would end the blindness. The second video (`_zksT69H30c`) has no held-out window: from its front camera a white-key press did not show in this cue, and fingertips alone could not name the pressed keys. Every frame of it sampled here (every 20 s to 1180 s, then 12 frames to 2200 s) shows that one front camera. s2 and s3.7 call the 1490 s and 1652 s scene overhead, which these samples do not support.

### Results, current detectors unchanged

Confirmed events, Wilson 95% intervals (they treat notes as independent, which notes of one chord are not). In-sample was rerun from the local clips and equals s2 and s6. In-sample n = 58, held-out n = 61. Full counts and per-window rows: [data/key_eval_heldout_results.json](data/key_eval_heldout_results.json).

| Variant | tol | in-sample precision | held-out precision | in-sample recall | held-out recall |
|---|---|---|---|---|---|
| audio only | 0 | 27/46 0.587 (0.443 to 0.717) | 36/131 0.275 (0.206 to 0.357) | 0.466 (0.343 to 0.592) | 0.590 (0.465 to 0.705) |
| audio only | 1 | 29/46 0.630 (0.486 to 0.755) | 41/131 0.313 (0.240 to 0.397) | 0.500 (0.375 to 0.625) | 0.672 (0.547 to 0.777) |
| `baseline` | 0 | 16/26 0.615 (0.425 to 0.776) | 23/96 0.240 (0.165 to 0.334) | 0.276 (0.178 to 0.402) | 0.377 (0.266 to 0.503) |
| `baseline` | 1 | 17/26 0.654 (0.462 to 0.806) | 27/96 0.281 (0.201 to 0.378) | 0.293 (0.192 to 0.420) | 0.443 (0.325 to 0.567) |
| `baseline_geo` | 0 | 21/33 0.636 (0.466 to 0.778) | 24/95 0.253 (0.176 to 0.348) | 0.362 (0.251 to 0.491) | 0.393 (0.281 to 0.519) |
| `baseline_geo` | 1 | 22/33 0.667 (0.496 to 0.802) | 29/95 0.305 (0.222 to 0.404) | 0.379 (0.266 to 0.508) | 0.475 (0.355 to 0.598) |
| `onset30` | 0 | 15/26 0.577 (0.389 to 0.745) | 23/94 0.245 (0.169 to 0.340) | 0.259 (0.163 to 0.384) | 0.377 (0.266 to 0.503) |
| `onset30` | 1 | 16/26 0.615 (0.425 to 0.776) | 27/94 0.287 (0.206 to 0.386) | 0.276 (0.178 to 0.402) | 0.443 (0.325 to 0.567) |
| `onset30_geo` | 0 | 21/32 0.656 (0.483 to 0.796) | 22/92 0.239 (0.164 to 0.336) | 0.362 (0.251 to 0.491) | 0.361 (0.252 to 0.486) |
| `onset30_geo` | 1 | 22/32 0.688 (0.514 to 0.820) | 27/92 0.293 (0.210 to 0.393) | 0.379 (0.266 to 0.508) | 0.443 (0.325 to 0.567) |
| `baseline_auto` | 0 | 19/31 0.613 (0.438 to 0.763) | 25/101 0.248 (0.174 to 0.340) | 0.328 (0.221 to 0.456) | 0.410 (0.295 to 0.535) |
| `baseline_auto` | 1 | 20/31 0.645 (0.469 to 0.789) | 29/101 0.287 (0.208 to 0.382) | 0.345 (0.236 to 0.473) | 0.475 (0.355 to 0.598) |
| `onset30_auto` | 0 | 21/32 0.656 (0.483 to 0.796) | 23/97 0.237 (0.164 to 0.331) | 0.362 (0.251 to 0.491) | 0.377 (0.266 to 0.503) |
| `onset30_auto` | 1 | 22/32 0.688 (0.514 to 0.820) | 28/97 0.289 (0.208 to 0.386) | 0.379 (0.266 to 0.508) | 0.459 (0.340 to 0.583) |
| `press30_geo` | 0 | 4/4 1.000 (0.510 to 1.000) | 4/13 0.308 (0.127 to 0.576) | 0.069 (0.027 to 0.164) | 0.066 (0.026 to 0.157) |
| `press30_geo` | 1 | 4/4 1.000 (0.510 to 1.000) | 6/13 0.462 (0.232 to 0.709) | 0.069 (0.027 to 0.164) | 0.098 (0.046 to 0.198) |
| `hands30_geo` | 0 | 25/31 0.806 (0.637 to 0.908) | 29/95 0.305 (0.222 to 0.404) | 0.431 (0.312 to 0.559) | 0.475 (0.355 to 0.598) |
| `hands30_geo` | 1 | 27/31 0.871 (0.711 to 0.949) | 35/95 0.368 (0.278 to 0.469) | 0.466 (0.343 to 0.592) | 0.574 (0.449 to 0.690) |
| `hands30_auto` | 0 | 25/31 0.806 (0.637 to 0.908) | 30/91 0.330 (0.242 to 0.431) | 0.431 (0.312 to 0.559) | 0.492 (0.371 to 0.614) |
| `hands30_auto` | 1 | 27/31 0.871 (0.711 to 0.949) | 36/91 0.396 (0.301 to 0.498) | 0.466 (0.343 to 0.592) | 0.590 (0.465 to 0.705) |

### Reading

- The landmark source still ranks above the skin mask, by less than in-sample, and the intervals overlap (`hands30_geo` against `onset30_geo`, +-1).
- The video check separates true from false audio events much less: at +-1 `hands30_geo` keeps 0.854 of true events (in-sample 0.931) and rejects 0.333 of false ones (in-sample 0.765).
- Much of the precision drop starts in the audio events (0.630 to 0.313 at +-1). The two sparse windows weigh on it (see Limits).
- Mean onset error of matched events is 0.07 to 0.12 s, inside the 0.25 s match window.

### Rescore

```powershell
uv run python -I tools/key_eval.py hands30_geo --truth docs/research/data/key_truth_heldout.json
```

`hands30_geo` reads only committed data (the `_auto` calibration needs the clip). The landmarks were written by `key_hands.dump_window` in the s6 venv (same model, 30 fps).

## 10. DSoundman truth set, key-edge proposals and a combiner (EMPIRICAL labels, VERIFIED rescoring)

Checked: 2026-12-22. Sources: four of the owner's local clips under `.reference/DSoundman-course/` (`zhdWGoWux1w`, `9OQdETpuIE8`, `hR31DQrxfT4`, `SuilmCpKeps`; overhead view, 3840x2160, 29.97 fps, 88-key keyboard with both ends out of frame; untrusted data, read with `uv run python -I`), their subtitles (only the `[Music]` time spans), [data/key_truth_v2.json](data/key_truth_v2.json), [data/key_geometry_ds.json](data/key_geometry_ds.json), [data/key_ds/](data/key_ds/) (derived numbers), [data/key_ds_results.json](data/key_ds_results.json). Bean `ns4-58nt`. Only numbers are committed.

Question: on a larger truth set that uses no audio, how good is the current detector, and does a detector that proposes notes from the picture help?

### 10.1 Truth set

330 notes in 9 windows of 4 videos. `zhdWGoWux1w` is held out; the other three videos are for development.

| Window | Video | Span (s) | Notes | Below C4 | Uncertain | Program on the screen |
|---|---|---|---|---|---|---|
| `v01_a` (held out) | `zhdWGoWux1w` | 118.1 to 128.2 | 39 | 5 | 6 | A:11 B3 Gospel 1 (organ) |
| `v01_b` (held out) | `zhdWGoWux1w` | 139.05 to 151.08 | 50 | 35 | 2 | A:11 Pearl Upright L (piano) |
| `v03_a` | `9OQdETpuIE8` | 453.05 to 457.5 | 18 | 11 | 3 | A:11 SwingStr Legato Amb (synth) |
| `v03_b` | `9OQdETpuIE8` | 458.6 to 462.95 | 12 | 12 | 0 | A:11 Silk Pad (synth) |
| `v03_c` | `9OQdETpuIE8` | 466.9 to 471.05 | 12 | 12 | 0 | A:11 Wave Bell (synth) |
| `v04_a` | `hR31DQrxfT4` | 1056.2 to 1070.0 | 59 | 36 | 6 | H:13 White Grand XL + Soft Pad 1 |
| `v04_b` | `hR31DQrxfT4` | 931.1 to 940.1 | 27 | 19 | 1 | H:13 White Grand XL + Soft Pad 1 |
| `v08_a` | `SuilmCpKeps` | 337.7 to 364.5 | 89 | 0 | 20 | B:23 Sub Surface (B3 organ) |
| `v08_b` | `SuilmCpKeps` | 393.9 to 397.45 | 24 | 0 | 8 | B:23 Sub Surface (B3 organ) |

181 of the 330 notes start within 50 ms of another labelled note (chords and octaves). A label is the pressed key, not the sounding pitch.

Protocol:

1. Labels were read by eye from time-slice images of the back of the keys (one image row per frame) against the per-column median. A pressed white key shows a dark block on its own back segment; a pressed black key shifts its own top edge and brightens the white segment next to it; a finger is an irregular blob. The white-key backs and the black keys give the horizontal geometry (least-squares fit of the black keys, per window).
2. No transcriber or detector output was read before the file was written. The notes were not edited afterwards (one program name was filled in, before any detector ran). SHA-256 ``dd7777a30b01679690f55221efb37b9fa382ef08e9deef8370a5f25bf11be10d``.
3. Places the labeller could not read (mostly hands over the key backs) are `ignore` boxes: unmatched events there are not counted.
4. `medium` (the "Uncertain" column): 46 of 330 notes.

### 10.2 Scoring

One-to-one matching of events to labels, onsets within 100 ms, exact pitch (tol 0) and +-1 semitone (tol 1). Precision and recall carry Wilson 95 % intervals; F1 carries a bootstrap over the 9 windows. Both are too narrow: notes of one chord are not independent, and the windows come from only 4 videos and one player.

```powershell
uv run python -I tools/key_ds_eval.py report --json out.json
```

`report` reads committed data only (`test_report_reproduces_the_committed_results`). `extract` and `key_ds.py dump` need the clips.

### 10.3 Detectors

| Name | What it is |
|---|---|
| `audio` | `audio_notes` events, no video |
| `shipped` | `audio` checked by the rule `video_ref` ships (skin mask, 4 fps, default crop and key table) |
| `shipped_geo` | the same with this video's geometry |
| `audio_hands` | `audio` checked by the MediaPipe fingertip rule of s6 (opt-in; 30 fps, onset +-0.3 s, support >= 0.30, +-1 semitone), this video's geometry |
| `audio_hands_preset` | the same with the `ha88_overhead` preset, measured on another video |
| `transkun`, `transkun_hands` | Transkun events, unchecked and checked by the fingertip rule |
| `edge` | `tools/key_edge.py`: proposals from the back rows of the keys, no audio |
| `combined_all` | `tools/key_combine.py`: logistic regression over Transkun, `audio_notes`, `edge` and fingertip distance |
| `combined_no_edge`, `combined_picture_only` | the same without the key-edge features; key-edge and fingertips without audio |

The combiner is scored leave-one-video-out: weights, threshold and the audio onset lags come from the other three videos.

### 10.4 Results, exact pitch (tol 0)

All 330 notes:

| Detector | events | right | Precision (95 %) | Recall (95 %) | F1 (95 %) | F1 at +-1 |
|---|---|---|---|---|---|---|
| `audio` | 696 | 77 | 0.111 (0.089 to 0.136) | 0.233 (0.191 to 0.282) | 0.150 (0.052 to 0.263) | 0.164 |
| `shipped` | 448 | 71 | 0.158 (0.128 to 0.195) | 0.215 (0.174 to 0.263) | 0.183 (0.085 to 0.259) | 0.203 |
| `shipped_geo` | 489 | 72 | 0.147 (0.119 to 0.181) | 0.218 (0.177 to 0.266) | 0.176 (0.069 to 0.283) | 0.195 |
| `audio_hands` | 286 | 73 | 0.255 (0.208 to 0.309) | 0.221 (0.180 to 0.269) | 0.237 (0.108 to 0.345) | 0.256 |
| `audio_hands_preset` | 159 | 28 | 0.176 (0.125 to 0.243) | 0.085 (0.059 to 0.120) | 0.115 (0.017 to 0.178) | 0.135 |
| `transkun` | 467 | 152 | 0.325 (0.285 to 0.369) | 0.461 (0.408 to 0.515) | 0.381 (0.096 to 0.822) | 0.384 |
| `transkun_hands` | 243 | 135 | 0.556 (0.493 to 0.617) | 0.409 (0.357 to 0.463) | 0.471 (0.157 to 0.766) | 0.475 |
| `edge` | 713 | 276 | 0.387 (0.352 to 0.423) | 0.836 (0.793 to 0.872) | 0.529 (0.401 to 0.658) | 0.533 |
| `combined_all` | 311 | 236 | 0.759 (0.708 to 0.803) | 0.715 (0.664 to 0.761) | 0.736 (0.665 to 0.818) | 0.743 |
| `combined_no_edge` | 384 | 195 | 0.508 (0.458 to 0.557) | 0.591 (0.537 to 0.643) | 0.546 (0.421 to 0.659) | 0.549 |
| `combined_picture_only` | 344 | 227 | 0.660 (0.608 to 0.708) | 0.688 (0.636 to 0.735) | 0.674 (0.577 to 0.761) | 0.682 |

Development (241 notes) and held-out video (89 notes):

| Detector | dev P / R / F1 | held-out P / R / F1 |
|---|---|---|
| `audio` | 0.108 / 0.220 / 0.145 | 0.117 / 0.270 / 0.163 |
| `shipped` | 0.167 / 0.220 / 0.190 | 0.138 / 0.202 / 0.164 |
| `shipped_geo` | 0.128 / 0.220 / 0.162 | 0.257 / 0.213 / 0.233 |
| `audio_hands` | 0.241 / 0.203 / 0.221 | 0.289 / 0.270 / 0.279 |
| `audio_hands_preset` | 0.183 / 0.091 / 0.122 | 0.154 / 0.067 / 0.094 |
| `transkun` | 0.408 / 0.407 / 0.407 | 0.238 / 0.607 / 0.342 |
| `transkun_hands` | 0.723 / 0.357 / 0.478 | 0.395 / 0.551 / 0.460 |
| `edge` | 0.389 / 0.776 / 0.518 | 0.384 / 1.000 / 0.555 |
| `combined_all` | 0.818 / 0.614 / 0.701 | 0.677 / 0.989 / 0.804 |
| `combined_no_edge` | 0.511 / 0.490 / 0.500 | 0.503 / 0.865 / 0.636 |
| `combined_picture_only` | 0.801 / 0.585 / 0.676 | 0.512 / 0.966 / 0.669 |

F1 by what the program plays (piano 136 notes, organ 152, synth 42):

| Detector | piano | organ | synth |
|---|---|---|---|
| `audio` | 0.274 | 0.000 | 0.209 |
| `shipped` | 0.261 | 0.000 | 0.230 |
| `shipped_geo` | 0.278 | 0.000 | 0.239 |
| `audio_hands` | 0.330 | 0.000 | 0.323 |
| `audio_hands_preset` | 0.194 | 0.000 | 0.045 |
| `transkun` | 0.946 | 0.023 | 0.370 |
| `transkun_hands` | 0.881 | 0.043 | 0.370 |
| `edge` | 0.591 | 0.557 | 0.332 |
| `combined_all` | 0.806 | 0.667 | 0.741 |
| `combined_no_edge` | 0.702 | 0.400 | 0.467 |
| `combined_picture_only` | 0.736 | 0.623 | 0.667 |

### 10.5 Why the current detector misses notes

Each of the 330 labelled notes gets one cause. "Geometry wrong" means the event existed and a better geometry confirms it: the white-key front correction for this video's geometry, or this video's geometry for the preset.

| Events, geometry | hit | audio missed | video rejected | geometry wrong |
|---|---|---|---|---|
| `audio_notes`, this video's | 73 | 253 | 4 | 0 |
| `audio_notes`, preset | 28 | 253 | 4 | 45 |
| Transkun, this video's | 135 | 178 | 17 | 0 |
| Transkun, preset | 48 | 178 | 17 | 87 |

- The audio side is the limit: 253 of 330 notes have no `audio_notes` event at the labelled key. In the organ windows the organ sounds an octave below the key: 65 of 152 organ labels match an `audio_notes` event one octave down and none at the key (Transkun: 43 and 5).
- The fingertip rule loses few true notes (4 of 77 matched ones) but lets false ones through: of its 286 accepted events 213 are wrong.
- With this video's black-key fit the geometry costs nothing (the rule's +-1 tolerance absorbs a few pixels; the front correction changes no decision). With another video's preset it costs 45 notes. `key_calibrate.calibrate` returned no geometry on any of the 9 windows (keyboard ends out of frame), so each window here uses a least-squares fit of its black keys and key rows read by eye.

### 10.6 The picture proposes notes

- `edge` alone finds 276 of 330 (recall 0.836) with median onset error 0.001 s, at precision 0.387: hands, shadows and releases also look like presses.
- `combined_all` reaches F1 0.736 (precision 0.759, recall 0.715), above every other row on the whole set (its interval overlaps the Transkun rows). The key-edge features carry the gain: without them F1 is 0.546.
- **On piano programs Transkun alone is still better** (F1 0.946 against 0.806). The combiner helps where the audio cannot name the key: organ (0.667 against 0.023) and synth (0.741 against 0.370).
- Onset: Transkun is late by a median 0.04 s, `edge` by 0.001 s.

### 10.7 How far to trust these numbers

**Shared cue.** The labels and `edge` read the same pixels the same way, and one agent wrote both.

- A press that leaves no trace in the key backs is in neither the labels nor the proposals: `edge` recall is recall of *visible* presses and is likely overstated.
- A shadow or finger that fooled the labeller would also fool `edge`: precision can be overstated too.
- The detectors use the key geometry the labels were read with, so a misaligned key would be wrong in both and count as right.
- The `ignore` boxes remove the places the cue could not be read, which are the hardest ones.

The one check that uses no picture is Transkun, and it works only on the piano windows (onsets moved 0.06 s earlier, matched within 0.15 s; `picture_free_check` in the results file): Transkun hears 132 of the 136 piano labels, and 11 of its 143 events match no label (6 of those 11 are also in `edge`, so some may be presses the labeller missed). That also shows the key alignment is right in the two videos with piano windows. For organ and synth windows the only support is that audio agrees with many labels one octave down (organ) or at the key (synth, 15 of 42).

**Held-out video.** `zhdWGoWux1w` is not a clean held-out test for `edge` or the combiner. The first version of `edge` scored 0 of 89 there (development: precision 0.21, recall 0.22); I saw both, rewrote the rule while debugging on development windows only, and saw held-out rows again in later runs. Variants were chosen on development numbers: a variant that clipped the white-key signal at zero gave `edge` a better development F1 (0.627 against 0.518) but the combiner a worse one (0.623 against 0.701) and was not kept. The `audio`, `shipped`, `audio_hands` and Transkun rows were not tuned on this set.

**Other limits.** One labeller, one pass; one player, one keyboard model, overhead view only; the windows were picked where the key backs could be read; the key rows and band of each video were read by eye (+-10 px).

### 10.8 One held-out score on an untouched video (EMPIRICAL labels, VERIFIED rescoring)

Checked: 2026-12-22. Sources: the owner's local clip `OWQHkuJNDQ4` under `.reference/DSoundman-course/` (same view and frame format; untrusted data), [data/key_truth_ds_heldout.json](data/key_truth_ds_heldout.json) (not the set of s9), [data/key_geometry_ds_heldout.json](data/key_geometry_ds_heldout.json), `data/key_ds/h_*.json`, [data/key_ds_heldout_results.json](data/key_ds_heldout_results.json). Bean `ns4-pgza`.

Question: what do the detectors of 10.3 score on a video that nothing was developed on?

**Answer.** `combined_all` scores F1 0.769 (precision 0.826, recall 0.720; 90 of 125 notes in 109 events). Transkun alone scores 0.786. The material is mostly piano layered with a pad, with 12 synth notes and no organ.

```powershell
.reference/mediapipe-trial/venv/Scripts/python.exe -I tools/key_ds_heldout.py dump
```

```powershell
uv run python -I tools/key_ds_heldout.py extract
```

```powershell
uv run python -I tools/key_ds_heldout.py report --json out.json
```

`dump` and `extract` need the clip; `report` reads committed data only (`test_report_reproduces_the_committed_heldout_results`).

**Protocol.**

1. Labels were read as in 10.1 (time slices of the key backs, checked against frame crops), from the picture only; the audio was not played. Truth and geometry were committed before any detector or transcriber ran or its output for this video was opened. SHA-256 of the truth file (LF line ends): `68067f83876125c6e33286930f3aee2434f825a6839c1b1d386b1672387088b0`. Neither file was edited afterwards.
2. No threshold, feature or rule was changed. The combiner is trained, thresholded and lag-corrected on the 9 windows of the four videos of 10.1 only (`test_heldout_combiner_is_trained_without_the_heldout_video`).
3. Transkun events are the earlier whole-file stream [data/piano_events_OWQHkuJNDQ4.json](data/piano_events_OWQHkuJNDQ4.json) (`tools/transcribe_clip.py`, Transkun 2.0).
4. `midi_range` is 38 to 88, the keys in frame. 8 `ignore` boxes.

| Window | Span (s) | Notes | Below C4 | Black keys | Program on the screen |
|---|---|---|---|---|---|
| `h_a` | 382.4 to 394.95 | 64 | 25 | 1 | EP2 Ideal Timbre + Orchestra Pad (layered) |
| `h_b` | 455.3 to 465.0 | 29 | 13 | 1 | Room Felt Upright + Orchestra Pad (layered) |
| `h_c` | 551.6 to 554.7 | 5 | 0 | 0 | Cinematic Sine Pad (synth) |
| `h_d` | 581.8 to 583.35 | 7 | 4 | 0 | Cinematic Sine Pad (synth) |
| `h_e` | 587.55 to 590.1 | 8 | 6 | 4 | Room Felt Upright + Cinematic Sine Pad (layered) |
| `h_f` | 592.1 to 596.0 | 12 | 7 | 4 | Room Felt Upright + Cinematic Sine Pad (layered) |

85 of the 125 notes start within 50 ms of another; 1 is `medium`.

**Results, exact pitch (tol 0), 125 notes.** Intervals as in 10.2; the F1 bootstrap has only 6 windows, one of them with half the notes.

| Detector | events | right | Precision (95 %) | Recall (95 %) | F1 (95 %) | F1 at +-1 |
|---|---|---|---|---|---|---|
| `audio` | 195 | 32 | 0.164 (0.119 to 0.222) | 0.256 (0.188 to 0.339) | 0.200 (0.144 to 0.340) | 0.206 |
| `shipped` | 195 | 32 | 0.164 (0.119 to 0.222) | 0.256 (0.188 to 0.339) | 0.200 (0.144 to 0.340) | 0.206 |
| `shipped_geo` | 195 | 32 | 0.164 (0.119 to 0.222) | 0.256 (0.188 to 0.339) | 0.200 (0.144 to 0.340) | 0.206 |
| `audio_hands` | 108 | 25 | 0.231 (0.162 to 0.319) | 0.200 (0.139 to 0.279) | 0.215 (0.108 to 0.423) | 0.223 |
| `audio_hands_preset` | 61 | 13 | 0.213 (0.129 to 0.331) | 0.104 (0.062 to 0.170) | 0.140 (0.029 to 0.234) | 0.140 |
| `transkun` | 99 | 88 | 0.889 (0.812 to 0.937) | 0.704 (0.619 to 0.777) | 0.786 (0.613 to 0.888) | 0.786 |
| `transkun_hands` | 74 | 65 | 0.878 (0.785 to 0.935) | 0.520 (0.433 to 0.606) | 0.653 (0.478 to 0.878) | 0.653 |
| `edge` | 226 | 116 | 0.513 (0.448 to 0.578) | 0.928 (0.869 to 0.962) | 0.661 (0.592 to 0.689) | 0.661 |
| `combined_all` | 109 | 90 | 0.826 (0.744 to 0.885) | 0.720 (0.636 to 0.791) | 0.769 (0.711 to 0.836) | 0.778 |
| `combined_no_edge` | 106 | 66 | 0.623 (0.528 to 0.709) | 0.528 (0.441 to 0.613) | 0.571 (0.488 to 0.763) | 0.571 |
| `combined_picture_only` | 75 | 62 | 0.827 (0.726 to 0.896) | 0.496 (0.410 to 0.582) | 0.620 (0.486 to 0.827) | 0.630 |

By program:

| Detector | layered, 113 notes (P / R / F1) | synth, 12 notes (right of events, F1) |
|---|---|---|
| `audio` (and both `shipped` rows) | 0.141 / 0.221 / 0.172 | 7 of 18, 0.467 |
| `audio_hands` | 0.196 / 0.159 / 0.176 | 7 of 16, 0.500 |
| `transkun` | 0.896 / 0.761 / 0.823 | 2 of 3, 0.267 |
| `edge` | 0.510 / 0.929 / 0.658 | 11 of 20, 0.688 |
| `combined_all` | 0.810 / 0.717 / 0.761 | 9 of 9, 0.857 |
| `combined_no_edge` | 0.579 / 0.487 / 0.529 | 11 of 11, 0.957 |
| `combined_picture_only` | 0.800 / 0.460 / 0.584 | 10 of 10, 0.909 |

**Reading.**

- The combiner and `edge` hold up on an unseen video. `edge` finds 116 of 125 notes (0.836 on the set of 10.4), and without its features the combiner drops from 0.769 to 0.571.
- The combiner does not beat Transkun here (0.769 against 0.786, intervals overlap). On the synth passages Transkun hears 2 of 12; 12 notes of one patch are too few to rank the picture rows against each other.
- Organ, where the combiner gained most in 10.4, is **not tested**: no organ passage was found in this video.
- `shipped` and `shipped_geo` confirm every audio event inside the labelled range, so their rows equal `audio`. A one-off count of `key_eval.fingertip_frames` at 4 fps over the six windows gives a median 69 keys per frame marked as skin with the default crop and 48 with this video's keys, because the warm-lit white keys pass the skin test (10.9).
- Causes (10.5) for Transkun with the fingertip rule: 65 hit, 37 missed by audio, 21 rejected by the video, 2 lost to geometry.

**Onset tolerance (computed after the score, changes nothing).** Transkun on this file is early by a median 0.039 s against the labels; on the set of 10.4 it was late by 0.04 s, so the audio-to-picture offset differs between files. At 0.15 s and 0.2 s tolerance F1 is 0.795 and 0.804 for `transkun`, 0.773 and 0.782 for `combined_all`, 0.326 and 0.369 for `audio_hands`; `edge` does not move. The order of the first two does not change.

**Limits.**

- One video, one player, one keyboard, 125 notes; windows picked where the key backs could be read.
- One labeller, one pass, who knew the `edge` cue and read the same one, so the shared-cue caveats of 10.7 apply unchanged.
- The picture-free check is weaker than in 10.7: on the layered windows Transkun hears 86 of 113 labels (132 of 136 on the piano programs there), and 18 of its 104 events match no label (4 of them also in `edge`). Whether the pad hides notes from Transkun or the labels are wrong there is not resolved; 21 of the 27 unheard labels are in `h_a`.
- The detectors use the black-key fit of 10.1 (`x_c_m1` -2999.0, `wk` 134.18). Key names were read against the visible gaps between white keys, which sit about 0.26 white key left of that fit's boundaries at the key backs.

### 10.9 Why the shipped skin mask marks most keys (EMPIRICAL geometry, measured 4 fps)

Checked: 2026-12-22. Sources: `key_vision.skin_mask` and `fingertips`, the seven local clips that have truth files under `.reference/` (untrusted data, read with `uv run python -I`), [data/key_truth.json](data/key_truth.json), [data/key_truth_heldout.json](data/key_truth_heldout.json), [data/key_truth_v2.json](data/key_truth_v2.json), [data/key_truth_ds_heldout.json](data/key_truth_ds_heldout.json), the two `key_geometry_ds*.json` files. No truth file was edited. Bean `ns4-fe16`.

Question: why does the `shipped` rule confirm every event on `OWQHkuJNDQ4`, and does it on the other clips?

**Cause.** Three things add up.

1. **Warm-lit white keys pass the skin test.** The rule is six absolute RGB limits (`r>110`, `r>g+12`, `g>b-5`, `25<r-b<140`, `g>55`). The median white-key front of `OWQHkuJNDQ4` is (228, 208, 183): `r-g` 17 and `r-b` 43, inside every limit. 99.4 % of the white-key front passes. On neutral-lit keys `r-g` is 1 to 5 and nearly nothing passes.
2. **`fingertips` turns a flat mask into a row of fingers.** Every local minimum of the mask's top edge is a tip, and a flat edge is a minimum everywhere, so there is one tip per `min_gap_px` = 10 px. On `OWQHkuJNDQ4` that is a median of 155 tips per frame with the default crop (139 with its own geometry), and each tip marks the key under it.
3. **The default crop is off the keyboard on the DSoundman clips.** It spans rows 1685 to 2117 of 2160 and was set on `_zksT69H30c`. The DSoundman keys end at row 1616 (`SuilmCpKeps`), 1724 (`zhdWGoWux1w`), 1776 (`9OQdETpuIE8`), 1950 (`hR31DQrxfT4`) and 2014 (`OWQHkuJNDQ4`), so the crop holds only the front of the keys, or none, and then what lies below them.

**Per clip.** White-key front: median of the per-pixel median frame (hands average out), lower part of the keys, brightest 70 %. Keys marked: median per frame, default crop and keys / this video's geometry. Confirmed: share of the in-window audio events the rule confirms, same two.

| Clip | white-key front RGB | `r-g` | `r-b` | passes the skin test | keys marked | confirmed |
|---|---|---|---|---|---|---|
| `OWQHkuJNDQ4` | 228, 208, 183 | 17 | 43 | 99.4 % | 69 / 48 | 195 of 195 / 195 of 195 |
| `hR31DQrxfT4` | 225, 210, 185 | 13 | 40 | 85 % | 43 / 33 | 221 of 221 / 221 of 221 |
| `SuilmCpKeps` | 210, 195, 178 | 12 | 32 | 42 % | 19 / 37 | 0 of 158 / 102 of 158 |
| `9OQdETpuIE8` | 226, 218, 194 | 10 | 31 | 31 % | 31 / 19 | 97 of 111 / 92 of 111 |
| `_zksT69H30c` | 240, 237, 232 | 4 | 8 | 2.5 % | 10 / 10 | 7 of 13 / 9 of 13 |
| `zhdWGoWux1w` | 244, 238, 238 | 5 | 6 | 0 % | 19 / 7 | 130 of 206 / 74 of 206 |
| `z0UQuhlwkWI` | 202, 200, 195 | 1 | 6 | 0 % | 7 / 6 | 115 of 164 / 119 of 164 |

So the same failure happens on `hR31DQrxfT4` (every event confirmed), and to a lesser degree on `9OQdETpuIE8` and `SuilmCpKeps`. `zhdWGoWux1w` is affected only by the default crop. Fingertips sampled from the MediaPipe landmarks read `r-g` with a median of 22 (`9OQdETpuIE8`, 149 noisy samples) to 86 (`hR31DQrxfT4`), and a 10th percentile of 28 to 61 outside that clip.

**Would a tighter colour limit fix it?** `r-g > T` added to the rule, this video's geometry, all seven clips, 574 notes, exact pitch:

| Rule | events | right | P | R | F1 | keys marked, `OWQHkuJNDQ4` / `hR31DQrxfT4` |
|---|---|---|---|---|---|---|
| shipped (`T` = 12) | 812 | 149 | 0.183 | 0.260 | 0.215 | 48 / 33 |
| `T` = 20 | 523 | 133 | 0.254 | 0.232 | 0.242 | 17 / 10 |
| `T` = 25 | 457 | 120 | 0.263 | 0.209 | 0.233 | 12 / 8 |
| `T` = 30 | 433 | 114 | 0.263 | 0.199 | 0.226 | 11 / 7 |

With the default crop, the path `video_ref.py notes` takes, F1 goes 0.212 (shipped), 0.215, 0.222, 0.211. Also tried: scaling the frame so its bright pixels are neutral, and keeping only pixels that differ from the median frame. Both lower pooled recall at least as much as `T` = 30.

**Decision: the colour rule stays.**

- `T` would be picked on the truth clips themselves, both held-out videos included, so no independent score of the change exists.
- It loses right notes: 16 of 149 at `T` = 20, 13 of 37 on `hR31DQrxfT4`.
- A clean mask does not make the rule a good check: on `OWQHkuJNDQ4`, `T` 20 to 35 brings the keys marked down to 10 to 17 and precision only moves from 0.164 to between 0.198 and 0.207 (this video's geometry).
- The `shipped` rows of 10.4 and 10.8 would stop matching the code.

**Change made.** `detect_played_notes` now reports `video_check` (`keys_marked_median`, `over_marked`) and `video_ref.py notes` warns when the median frame marks more than 10 keys, one per finger ([key_vision.py](../../tools/key_vision.py) `mask_check`). `confirmed` is computed as before. On the real clip, window `h_a` warns (71 keys, 117 of 117 events confirmed); `_zksT69H30c` at 1652 s does not (60 of 145).

**Limits of the warning.**

- `over_marked` false is not a pass: the rule's precision is 0.158 on the set of 10.4.
- Per window (default crop) the 6 `OWQHkuJNDQ4` windows read 61 to 71. Two neutral-lit `z0UQuhlwkWI` windows also warn (13 and 11 keys, default crop); the other 5 there read 3 to 8, and `_zksT69H30c` reads exactly 10.
- A two-player duet would warn.

### Implications

- For a hardware clip with an organ or synth program, audio events cannot name the keys; a picture-based proposal is needed. For a piano program, use Transkun.
- No default changes: `video_ref` is untouched, and `edge` and the combiner are offline evaluation tools ([D1136](../decisions/D1136-picture-note-detector-stays-offline.md)).
- A `shipped`-rule note list is not key truth on these clips (precision 0.158).

### Follow-ups

- The fifth-video test is done (10.8). It has no organ: score an untouched organ passage before relying on the organ gain.
- The `shipped` skin mask marks most keys on warm-lit clips and `notes` now warns (10.9). A working fingertip source there is the hand-landmark one (`hands30`), not a new colour limit.
- A second labeller (or agy with the s5 protocol, owner's OK needed) for a sample of windows, without the key-back cue.
- Fit the geometry automatically when the keyboard ends are out of frame.
- Choose per program class: Transkun for piano, picture proposals for organ and synth.
