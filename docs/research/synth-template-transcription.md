# Template transcription of synth clips (emulator voice as dictionary)

Checked: 2026-12-21.
Sources: [organ-template-transcription](organ-template-transcription.md), [synth-transcription-muscriptor](synth-transcription-muscriptor.md), [piano-transcription](piano-transcription.md) s5, `tools/template_transcribe.py` (`SYNTH` preset), `tools/template_synth.py`, `tools/note_onset_eval.py`, `tools/synth_template_eval.py`, `tools/synth_template_control.py`, [synth_template_results.json](data/synth_template_results.json), [synth_template_clips.json](data/synth_template_clips.json), hardware clips of `_zksT69H30c` and `z0UQuhlwkWI`, committed Transkun 2.0 and Dettato streams.
Question: the organ note found that the emulator's own voice, rendered one key at a time, names the keys of an organ clip better than Transkun. Does the same hold for synth clips, scored against the video-confirmed notes, and is it good enough to become a note source for `emu_vs_hw.py --events-from`?

**Answer: no.** On the four headline clips the template notes do not beat Transkun (onset F1 with pitch at 100 ms 0.158 against 0.204; worse on two clips, equal on two). Their union and intersection with Transkun do not either. No option was added to `emu_vs_hw.py`, no default moved (D22 / D136 untouched), and the D22 guard clips were not re-scored with it.

## 1. Method

| Step | What | Status |
|---|---|---|
| Templates | `ns4 render-patch` (built by `emu_vs_hw.render_cmd`) of keys 24 to 108, one per 1.5 s, flags `--synth-chain strip --synth-p table` (the engine default), mean magnitude spectrum of the first 0.5 s after 0.05 s (stabs decay), magnitude power 0.7, unit norm | design; 0.7 EMPIRICAL (s2.2) |
| Arpeggiator | the program is rebuilt with `arp_enabled` and `pattern.enabled` off on every synth layer (`template_synth.py`), so a held key renders the plain voice. Horizon Whl: layers a, c; Boxxx: a, b, c and the c pattern; the other programs have none | design |
| Layers, splits | not separated: every key is rendered through the whole program, so a key of a layered or split program is one template holding every layer sounding at that key | design |
| Noise layers, hats, kick tails | two nuisance columns (flat, 1/f) are fitted with the keys and dropped, so broadband energy does not become notes | ASSUMED (control, s4) |
| Detune, unison | already inside the rendered template (the program's own detune); no extra model | design |
| Fit, notes | as the organ note (multiplicative updates, 300 iterations, median 5 frames, merge 0.15 s, drop under 0.12 s, threshold 0.3 of the 99.5th percentile) | ASSUMED / EMPIRICAL (organ) |
| Hardware audio | resampled by FFT to the template render rate (48 kHz; `zq_boxxx.wav` is 44.1 kHz) | design |
| Onset bias | 0.45 windows (organ 0.574) | EMPIRICAL (s2.2) |

Every tunable is a field of `template_transcribe.Config` stored with the templates (`ORGAN` keeps the organ values: the 8 organ tests pass unchanged).

## 2. Findings

### 2.1 The confirmed notes name the sounding pitch, not the key (MEASURED)
`video_ref.py notes` takes the pitch of each note from the audio (`audio_notes`) and only asks the video whether a fingertip is near that key. A synth layer with an octave shift sounds `key + 12 * octave`. `80s Sci-Fi` has synth layer a at octave -1 (piano layer a at 0): the template keys matched the confirmed notes only after moving them 12 semitones (same-pitch matches at 100 ms, shift -24 / -12 / 0 / +12 / +24: 3 / **44** / 8 / 2 / 1). Template notes are therefore converted to sounding pitch with `key_offset` of the clip (`synth_template_clips.json`: -12 for `sci_fi_80s`, 0 for the others, whose synth layers are all at octave 0). This is read from the program, not chosen from the score. The diagnostic matches for every clip are in `key_shift_matches` of the results file; for Horizon Whl a shift of -12 gives 13 matches against 7 at 0, which this note does not resolve (split zones 41 / 53 / 77, 3 synth layers).

**Possible effect on the guard clips (not verified):** `emu_vs_hw.py` replays the confirmed notes as keys, so for a program with an octave shift the emulator would sound `octave` below the hardware. For `sci_fi_80s` (octave -1) the replay would be an octave low. Not re-run here; listed as follow-up.

### 2.2 Tuning on the emulator render of one clip (MEASURED, tuning clip only)
`sci_fi_80s` is the tuning clip and is left out of the headline. Its 311 confirmed keys (in range) were replayed through the emulator and the audio transcribed with the clip's templates (control of s4). Onset F1 at 100 ms with pitch, settle 0.05 s, body 0.5 s: compression 1.0 0.729, **0.7 0.775**; threshold 0.2 0.634 against 0.3 0.775; onset bias 0.30 / 0.45 / 0.574 / 0.70 windows: median onset error -17 / -4 / +6 / +17 ms (F1 0.781 / 0.778 / 0.775 / 0.771). Nothing was tuned on a hardware clip or on a headline clip. On the hardware audio of `sci_fi_80s` a grid (compression 0.5 to 1.0, whitening 40 and 100 bins, FMAX 3 to 9 kHz, threshold, median length, no nuisance columns, settle 0.25 s) moved the pitch F1 only between 0.06 and 0.10 after the octave fix of s2.1 and was not used to choose anything (`whiten` stays a field, default off).

### 2.3 Headline: hardware clips against the confirmed notes (MEASURED)
Onset match, one-to-one, same MIDI number unless stated; tolerance 100 ms. R / P = recall / precision (P is a lower bound: the confirmed set is the detector's selection, not every key played). `tools/synth_template_eval.py evaluate`.

| Clip (confirmed) | Source | Notes | F1 50 ms | F1 100 ms | R / P 100 ms | F1 100 ms no pitch | Same key / class / any (half covered) |
|---|---|---|---|---|---|---|---|
| Horizon Whl (172) | **Template** | 245 | 0.014 | 0.034 | 0.041 / 0.029 | 0.547 | 0.08 / 0.27 / 0.95 |
| | Transkun | 275 | 0.076 | **0.139** | 0.180 / 0.113 | 0.510 | 0.01 / 0.02 / 0.10 |
| | Transkun merged 0.3 s | 128 | 0.040 | 0.087 | 0.076 / 0.102 | 0.413 | 0.15 / 0.19 / 0.94 |
| | Intersection | 17 | 0.011 | 0.021 | 0.012 / 0.118 | 0.116 | 0.02 / 0.02 / 0.26 |
| | Union | 503 | 0.056 | 0.104 | 0.203 / 0.070 | 0.474 | 0.08 / 0.27 / 0.95 |
| Leaky Stabs II (288) | **Template** | 213 | 0.088 | 0.168 | 0.146 / 0.197 | 0.451 | 0.20 / 0.28 / 0.69 |
| | Transkun | 162 | 0.102 | 0.164 | 0.128 / 0.228 | 0.471 | 0.00 / 0.00 / 0.02 |
| | Transkun merged | 113 | 0.100 | **0.170** | 0.118 / 0.301 | 0.429 | 0.01 / 0.03 / 0.23 |
| | Intersection | 52 | 0.076 | 0.124 | 0.073 / 0.404 | 0.259 | 0.07 / 0.09 / 0.39 |
| | Union | 323 | 0.105 | **0.173** | 0.184 / 0.164 | 0.520 | 0.20 / 0.28 / 0.69 |
| Grand Pad (146) | **Template** | 241 | 0.072 | 0.155 | 0.205 / 0.124 | 0.501 | 0.42 / 0.60 / 1.00 |
| | Transkun | 127 | 0.139 | **0.234** | 0.219 / 0.252 | 0.498 | 0.19 / 0.28 / 0.80 |
| | Transkun merged | 120 | 0.143 | 0.233 | 0.212 / 0.258 | 0.489 | 0.19 / 0.29 / 0.82 |
| | Intersection | 69 | 0.102 | 0.186 | 0.137 / 0.290 | 0.409 | 0.21 / 0.38 / 0.84 |
| | Union | 299 | 0.090 | 0.184 | 0.281 / 0.137 | 0.490 | 0.47 / 0.64 / 1.00 |
| Boxxx (87) | **Template** | 96 | 0.153 | 0.273 | 0.287 / 0.260 | 0.361 | 0.38 / 0.44 / 0.78 |
| | Transkun | 85 | 0.140 | **0.279** | 0.276 / 0.282 | 0.384 | 0.20 / 0.21 / 0.59 |
| | Transkun merged | 77 | 0.146 | **0.280** | 0.264 / 0.299 | 0.390 | 0.20 / 0.22 / 0.64 |
| | Dettato | 406 | 0.032 | 0.085 | 0.241 / 0.052 | 0.308 | 0.40 / 0.49 / 0.83 |
| | Intersection | 70 | 0.140 | 0.268 | 0.241 / 0.300 | 0.357 | 0.30 / 0.36 / 0.69 |
| | Union | 111 | 0.141 | 0.263 | 0.299 / 0.234 | 0.374 | 0.38 / 0.44 / 0.79 |

Mean over the four headline clips (F1 at 50 / 100 ms with pitch, 50 / 100 ms without):

| Source | 50 ms | 100 ms | no pitch 50 ms | no pitch 100 ms |
|---|---|---|---|---|
| Template | 0.082 | 0.158 | 0.320 | 0.465 |
| Transkun | 0.114 | 0.204 | 0.287 | 0.466 |
| Transkun merged 0.3 s | 0.107 | 0.193 | 0.267 | 0.430 |
| Union | 0.098 | 0.181 | 0.324 | 0.465 |
| Intersection | 0.082 | 0.150 | 0.190 | 0.285 |

Paired bootstrap over the four clips (10,000 resamples, 95 %, `note_source_eval.paired_bootstrap`, template minus other, F1 100 ms with pitch): against Transkun **-0.047** (-0.092 to -0.001), against merged Transkun -0.035 (-0.066 to -0.005), against the union -0.023 (-0.054 to +0.003), against the intersection +0.008 (-0.020 to +0.034). Without pitch: -0.001 (-0.021 to +0.023) against Transkun. Four clips is the whole sample: the bootstrap has about 35 distinct resamples, the per-clip differences are -0.105 (Horizon Whl), +0.004 (Leaky), -0.079 (Grand Pad), -0.006 (Boxxx), Horizon Whl and Grand Pad drive the mean, and the upper bound (-0.001) is at zero. The verdict is therefore only that the template **does not beat Transkun** (not that it is worse); without the pitch they are equal. Horizon Whl also has an unresolved offset (13 matches at -12 semitones against 7 at 0, s2.1), and without pitch the template is above Transkun there (0.547 against 0.510). Per clip, resampling the confirmed notes (recall at 100 ms, template minus Transkun, `recall_100ms_template_minus_transkun`): Horizon -0.140 (-0.203 to -0.076), Leaky +0.017 (-0.021 to +0.056), Grand Pad -0.014 (-0.082 to +0.055), Boxxx +0.011 (-0.046 to +0.069); these notes are not independent (repeated keys, one pass), so the intervals are optimistic.

- **Coverage favours the template** (same key 0.08 to 0.42 against 0.00 to 0.19) because its notes are held, while Transkun gives piano-length notes that cover under half of a stab; that is a length effect (merging Transkun at 0.3 s lifts Horizon to 0.15), not extra correct keys: the onset scores above are the fair comparison.
- **Timing:** median onset error of same-pitch notes against the video key-down (positive = late): template +7 to +60 ms (Horizon +7, Leaky +60, Grand Pad +54, Boxxx +59), Transkun +23 to +48 ms (same sign and size as the MuScriptor note).
- **Arpeggiator kept** (templates rendered with the arp on): Horizon F1 100 ms 0.034 to 0.030, Boxxx 0.273 to 0.270, so the arp handling is not what limits the score.
- **Guard clip `sweep_12db`** (not in the headline): Transkun finds 19 notes (F1 0.00 with pitch), the template 229 (F1 0.065 with pitch, 0.54 without): neither is usable.
- **`sci_fi_80s`** (tuning clip, reported only): template 0.158 / Transkun 0.170 (F1 100 ms with pitch).

### 2.4 Against MuScriptor and Dettato (committed numbers)
MuScriptor was not run again (no stream is committed, only [muscriptor_agreement.json](data/muscriptor_agreement.json)); its numbers use the other matcher (`transcribe_agree.py`, exact key, greedy per confirmed note). Recall / precision at +-150 ms, exact key:

| Clip | Template (this note) | Transkun (this matcher) | Transkun (committed) | MuScriptor medium | MuScriptor large |
|---|---|---|---|---|---|
| Horizon Whl | 0.064 / 0.045 | 0.209 / 0.131 | 0.198 / 0.124 | 0.186 / 0.091 | 0.12 / 0.06 |
| Leaky Stabs II | 0.194 / 0.263 | 0.142 / 0.253 | 0.14 / 0.25 | 0.23 / 0.32 | 0.24 / 0.24 |
| Grand Pad | 0.295 / 0.178 | 0.260 / 0.299 | 0.25 / 0.28 | 0.21 / 0.30 | 0.25 / 0.31 |

The template is below MuScriptor on Horizon and Leaky, above on Grand Pad recall and below it on precision; nothing separates the three sources. Dettato exists only for the Boxxx clip: 406 notes of flat velocity, F1 0.085 at 100 ms with pitch, below both.

## 3. Union and intersection of template and Transkun (MEASURED)
Two notes are the same when the key matches and the onsets are within 100 ms. The **intersection** raises precision (Leaky 0.404, Boxxx 0.300, Grand Pad 0.290) and drops recall (0.01 to 0.24), so F1 falls (mean 0.150 against 0.204 for Transkun). The **union** raises recall (Horizon 0.203, Leaky 0.184, Grand Pad 0.281 against 0.18 / 0.13 / 0.22 for Transkun) and drops precision by about the same, F1 0.181 against 0.204. Neither makes a better source than Transkun alone; the intersection at 50 to 70 notes is a candidate for "notes both find" only if the question is precision.

## 4. Circularity and controls (MEASURED)
The template is rendered by the emulator, and the thing being corrected downstream is the emulator voice. A fit against hardware can therefore name the key whose *emulator* sound is closest to the hardware, which may be a different key when the emulator is wrong. Two controls (`synth_template_eval.py control`, the confirmed notes replayed as known keys through the arp-off program, 5 min):

| Clip | Keys | Same voice F1 100 ms (R / P) | Other voice (`--synth-chain legacy`) | Hardware (s2.3) |
|---|---|---|---|---|
| sci_fi_80s (tuning) | 311 | 0.781 (0.749 / 0.815) | 0.487 | 0.158 |
| sweep_12db | 138 | 0.444 | 0.016 | 0.065 |
| Horizon Whl | 172 | 0.492 | 0.191 | 0.034 |
| Leaky Stabs II | 288 | 0.553 | 0.576 | 0.168 |
| Grand Pad | 146 | 0.814 | 0.836 | 0.155 |
| Boxxx | 87 | 0.686 | 0.338 | 0.273 |

- **Same voice** is the ceiling and circular on purpose: the dictionary made the audio. It is 0.44 to 0.81, so even a perfect voice leaves ghost notes and misses on dense or layered playing (Horizon 0.49).
- **Other voice** is the cost of a voice mismatch with no hardware or label noise in it. A different emulator chain drops F1 by 0.2 to 0.4 on four clips (not on Leaky or Grand Pad, where the legacy chain and the strip chain render nearly the same notes: the piano layer dominates Grand Pad). Hardware is a larger mismatch than the legacy chain and has noisy labels, so 0.03 to 0.27 is the expected order.
- **Cross-check against the confirmed notes (s2.3)** is the only check independent of the emulator, and it ties or loses to Transkun. A gap-score re-render would add nothing here: the template notes replayed in the emulator would be scored against hardware by the same metric the fit used.
- **Example of an absorbed error:** the octave of s2.1. The fit names the key whose emulator sound matches, and the emulator's octave shift and the reference's sounding pitch decide whether that is "right".
- **Transkun on the control audio was not run** (the Transkun CLI is not installed on this machine; the organ note ran it, s2.1 there: Transkun reports the sounding pitch).

## 5. Limits
- The reference is the detector's selection of sounding pitches near a fingertip (`piano-transcription` s5): every score bounds agreement. Precision is a lower bound; recall may miss true notes the detector never confirmed.
- Four headline clips, one render each, one tuning clip; confirmed sets of 87 to 288 notes of one pass. The bootstrap intervals are optimistic.
- `key_offset` is read from the first enabled synth layer's octave; a program with layers at different octaves (none of the six programs: only `80s Sci-Fi` has an octave other than 0) would be ambiguous.
- The hardware numbers use the lossy YouTube audio; the template fit sees the same spectrum the gap score does.
- MuScriptor rows come from the committed agreement file with another matcher; no MuScriptor stream for Boxxx.

## Implications
- For synth clips Transkun stays the note source; the template notes add nothing the onset scores reward. Do not add a template option to `emu_vs_hw.py --events-from` (decision D377).
- The weak evidence of the D22 guard clips is not repaired by this: their confirmed notes are sounding pitches from an audio detector and replay as keys.
- Octave-shifted programs: the replay of sounding pitch as keys is probably an octave low for `sci_fi_80s`.

## Follow-ups
- Re-run `sci_fi_80s` with the notes replayed at `+12` (key = sounding - octave) and compare the gap score (D22 guard; needs the owner's OK to touch any default).
- Run MuScriptor on the Boxxx clip and keep its streams, so union / intersection with it can be scored.
- A voice-mismatch-robust fit (per-key gain on the spectral envelope, or a learned correction) would be the next attempt; the whitening of this note did not help on the tuning clip.

Reproduce (paths: `.reference/`, `V` = the Part A webm, `B` = the factory `.ns4b`, `N` = release `ns4`):
`uv run python tools/video_ref.py notes V --at 290 --duration 30 --events-out h.json`; `uv run python tools/synth_template_eval.py confirmed h.json --at-s 290 --out docs/research/data/events_zksT69_horizon_whl_video_confirmed.json`; templates: `uv run python tools/template_transcribe.py templates --entry "Program/Bank A/Horizon Whl.ns4p" --backup B --ns4 N --workdir wk/t_horizon_whl --out wk/t_horizon_whl/w.npz --preset synth --flags --synth-chain strip --synth-p table` (each clip, workdir `t_<id>`); hardware clips `emu_vs_hw.prepare_segment` into `wk/<segment>/hw.wav`; `uv run python tools/synth_template_eval.py evaluate --workdir wk --clips-dir .reference/dettato-trial/clips --out results.json`; `... control --workdir wk --ns4 N --backup B --out control.json`. Tests: `tools/tests/test_template_transcribe.py`, `test_template_synth.py`, `test_note_onset_eval.py`, `test_synth_template_eval.py`.
