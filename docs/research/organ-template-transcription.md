# Organ transcription with the emulator's own voice as templates

Checked: 2026-12-19.
Sources: [dettato-trial](dettato-trial.md), `tools/template_transcribe.py`, [organ_template_results.json](data/organ_template_results.json), hardware clips of z0UQuhlwkWI (`emu_vs_hw.py`, velocity 88), Transkun 2.0.1 (CLI, CPU).
Question: Transkun hears an organ as piano notes (octave offsets, Leslie re-triggers). Can the emulator's own organ voice, rendered one key at a time, be the dictionary that names the pressed keys of a hardware clip?

## 1. Method (`tools/template_transcribe.py`)

| Step | What | Status |
|---|---|---|
| Templates | render keys 36 to 96 one at a time with the clip's program (`ns4 render-patch`), mean magnitude spectrum of each note (4096 FFT, hop 512, below 6 kHz), unit norm | design |
| Fit | hardware spectrogram `V ~ W H`, `H >= 0`, multiplicative updates, 300 iterations | ASSUMED iteration count |
| Notes | activation above 0.3 of the clip's 99.5th percentile, 5-frame median, merge gaps under 0.15 s, drop notes under 0.12 s, onsets moved by 0.574 windows | EMPIRICAL (tuned on one render, below) |
| Tests | 8 synthetic-tone tests (`test_template_transcribe.py`): templates, activations, thresholds, bias, melody recovery | MEASURED |

## 2. Findings

### 2.1 Transkun reports the sounding pitch, not the key (MEASURED, one clip)
The emulator rendered B3 Shade with the 33 merged Transkun notes of the hardware clip as keys, and Transkun transcribed that audio. Onset F1 at 50 ms with pitch: **0.00**; pitchless **0.81**; after adding 12 semitones **0.56**. Its pitches were 12 below the keys (50 for key 62, 69 for key 81). This fits the octave conflicts between sources that `clip_prep` counts (86 on B3 Chords in the three-way run of PR 955, not merged when this was written).

### 2.2 The gap score does not decide the octave (MEASURED)
Transkun notes (merged at 0.3 s) moved by -24, -12, 0, +12 semitones, gap score:

| Clip | -24 | -12 | 0 | +12 |
|---|---|---|---|---|
| B3 Shade | 8.22 | **4.00** | 6.35 | 7.09 |
| B3 Chords | 8.69 | 4.12 | 4.56 | **3.73** |
| B3 Jazz Split | 10.32 | **5.91** | 10.74 | 7.20 |
| B3 Old Forest | 7.35 | 2.99 | 5.77 | **1.55** |
| Vox | 16.66 | 12.85 | 8.61 | **4.12** |

The best shift differs per clip and for Shade it contradicts 2.1 (-12 best on hardware, +12 right in the emulator render). The score is a band-level spectrum comparison, so an octave move acts as a tilt; it cannot confirm that a key is right.

### 2.3 Template notes against Transkun and Dettato (MEASURED, 5 clips)
Gap score on hardware, velocity 88 (the organ ignores velocity), lower is better:

| Clip | Template notes | Transkun | Dettato |
|---|---|---|---|
| B3 Shade (tuning clip) | 3.67 | 7.27 | 5.01 |
| B3 Chords | 2.56 | 3.64 | 6.11 |
| B3 Jazz Split | 4.48 | 10.43 | 8.88 |
| B3 Old Forest | 2.81 | 5.73 | 7.51 |
| Vox | 1.43 | 8.44 | 1.40 |

Paired bootstrap (`note_source_eval.py`, floor 2.4 for non-piano), template minus other, without B3 Shade: against Transkun **-4.24** (95 % -6.48 to -2.00), against Dettato **-3.16** (-4.55 to -1.08), both beyond the floor. With all five: -4.11 and -2.79. Against the best Transkun octave shift per clip (table 2.2, an oracle choice) the template notes are lower on 4 of 5 clips and higher on Old Forest (2.81 against 1.55). Against Dettato they are lower on 4 of 5 and equal on Vox (1.43 against 1.40).

### 2.4 In-domain accuracy (MEASURED, one clip)
Template notes on the emulator render of B3 Shade (known keys): 53 notes against 33, precision 0.57, recall 0.91, onset F1 0.70 at 50 ms (0.73 at threshold 0.4, tuned on this clip). Transkun on the same audio: see 2.1.

### 2.5 Fingertip-confirmed keys, B3 Old Forest (MEASURED, one clip)
`video_ref.py notes --at 1264 --duration 12` found 130 audio notes and **34 confirmed by the fingertip detector** ([events_z0uqu_oldforest_video_confirmed.json](data/events_z0uqu_oldforest_video_confirmed.json)): 27 in MIDI 28 to 48 (left hand; the frame at 21:04 shows the hand over about F2 to D3) and 7 in 75 to 83. The clip is in the frozen test split and was not used for tuning. `tools/note_coverage.py` asks whether a source note of the same key covers at least half of each confirmed note (onset F1 fails here: sources join the repeated 0.3 s bass notes):

| Source | Notes | Same key | Same pitch class | Time only |
|---|---|---|---|---|
| Template notes | 52 | **8 of 34** (0.24) | 14 (0.41) | 29 (0.85) |
| Dettato | 56 | 2 (0.06) | 7 (0.21) | 28 (0.82) |
| Transkun, merged 0.3 s, shifts -12, 0, +12 | 51 | 0 | 1 (0.03) | 18 (0.53) |

Octave shifts of Transkun do not help: it finds the right pitch class for 1 of 34 notes, so its error on this clip is not an octave. Template against Dettato, same key: one-sided exact test p = 0.04; against Transkun p = 0.003. **Caveat:** the 34 notes are not independent (repeated bass notes of a few keys), so these p-values are optimistic; read them as an ordering, not as significance. Even the best source finds fewer than a quarter of the confirmed keys: the template method is better here, not good. The confirmed set is also the detector's selection (notes a fingertip was near), not every key played. Extending the template range down to MIDI 21 gave the same 8 of 34.

## 3. Limits

- **Circular score.** The fit matches the hardware spectrum with the emulator voice and the metric compares spectra, so a lower gap score follows partly by construction. It does not show that the keys are right; only B3 Old Forest has confirmed notes (2.5, 34 notes, one clip); the other four organ clips have none.
- **Test-split contamination.** The thresholds were tuned on the emulator render of B3 Shade, which is in the frozen test split of `note-source-validation.md` (PR 960, not merged when this was written). That clip is reported but left out of the headline comparison; B3 Old Forest (test split) was not used for tuning.
- **Five clips,** one render each; the thresholds are untested on other programs, drawbars, Leslie speeds or pianos.
- **Precision 0.57 in-domain:** about 40 % of the notes are ghosts (harmonic or fragments). Replayed, ghosts add energy the spectrum already has.
- The method assumes the hardware drawbars and Leslie match the emulator's rendering of the same program; where they do not, the templates mis-name keys (not tested).

## Implications

- For organ clips, Transkun notes need the octave handled; a template transcription is a candidate note source for them, ahead of the stock Transkun and Dettato streams on the gap score, unproven on accuracy.
- Gap score cannot choose between octave shifts or tell good notes from ghosts. On the one clip with confirmed keys the template notes find the most (8 of 34), still under a quarter; Transkun finds none at its own pitch or shifted by an octave.

## Follow-ups

- Confirm keys on the other organ clips (the Old Forest set is 34 notes of one clip).
- Ghost suppression (per-frame sparsity, harmonic penalty) and a precision check in-domain.
- Synth clips: [synth-template-transcription](synth-template-transcription.md) (does not beat Transkun, D377).
- Run the frozen test clips only once the thresholds are fixed; add this source to `emu_vs_hw.py --events-from` only after that.

Reproduce: `python tools/template_transcribe.py templates --entry "Program/Bank A/B3 Shade.ns4p" --backup <ns4b> --ns4 target/release/ns4.exe --workdir W --out W/W.npz`, then `transcribe --wav hw.wav --templates W/W.npz --at-s <video start> --out notes.json` and `emu_vs_hw.py --events-from notes.json`.
