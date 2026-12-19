# Clip pre-processing: reference packs, Dettato input and a source range per clip

- **Checked:** 2026-12-19
- **Sources (local, never committed):** [dettato-trial](dettato-trial.md) (Dettato 2.0.1, clips and MIDI in `.reference/dettato-trial/`), Transkun stream [data/piano_events_z0UQuhlwkWI.json](data/piano_events_z0UQuhlwkWI.json), `video_ref.py notes` (fingertip-confirmed keys; Boxxx from [events_z0uqu_boxxx_video_confirmed.json](data/events_z0uqu_boxxx_video_confirmed.json)), `tools/emu_vs_hw.py`, `ns4` built from `origin/main` 8dac58e02, v1.66 factory backup, the hardware video `z0UQuhlwkWI` ([ref-video-z0uqu](ref-video-z0uqu.md)). Earlier negative results kept in view: Transkun synth adapters (D113, [transkun-synth-finetune-plan](transkun-synth-finetune-plan.md)) and [synth-transcription-muscriptor](synth-transcription-muscriptor.md). Numbers: [data/clip_prep_results.json](data/clip_prep_results.json).
- **Question:** can the clips be prepared so that a gap number does not depend on one note source, in particular for arpeggiator clips where the audio onsets come from the arp and not from the player?

Tags per `.agents/rules/provenance-in-code.md`. No default, audio or core change (D22); no audio, MIDI or weights committed.

## 1. What was added

| Tool | Does | Tests |
|---|---|---|
| `tools/dettato_events.py` | Dettato MIDI to a replay stream: per-track name kept, drums dropped, clip-relative times; velocity `keep`, `uniform:N` or `quantile` (rank-map onto the Transkun velocities of the window) | `test_dettato_events.py` |
| `emu_vs_hw.py --events-from dettato:DIR [--dettato-velocity ...]` | reads `DIR/<segment id>.mid` (or `seg["clip"]`), through `emu_events.segment_stream` | same, plus `test_emu_events.py` |
| `tools/clip_prep.py` | `classify_program` (arp / organ / key from `section_enable_i` and the synth layers' arp or pattern flags), `key_intervals`, `held_keys_stream`, `consensus` (two sources, same pitch, 50 ms; octave conflicts counted, not kept), `range_report` (spread above 3 gap-score points = unreliable), CLI `pack` and `report` | `test_clip_prep.py` |
| `tools/clip_metrics.py` | note-independent: onset-envelope period, phase lag, band deltas on frames where the held key set is stable | `test_clip_metrics.py` |

Classification is VERIFIED against the four decoded programs (Boxxx `section_enable_i` 3 with arp on, Dual Gates 1 with arp and patterns, Vox 4, B3 Shade 4); the bit meaning (1 synth, 2 piano, 4 organ) is read from those four, ASSUMED for the rest.

## 2. Results (4 clips, same hardware clips as the trial)

Gap score, emulator against hardware, lower is better. Sources: Transkun own velocities, Dettato at its own velocities / uniform 88 / quantile-mapped, consensus (Transkun and Dettato agree), held keys (Boxxx: 87 and Dual Gates: 25 fingertip-confirmed notes merged into held runs).

| Clip | Type | Transkun | Dettato keep | Dettato u88 | Dettato quantile | Consensus | Held keys | Spread | Unreliable |
|---|---|---|---|---|---|---|---|---|---|
| A:28 Boxxx | arp | 5.43 | 4.81 | 4.32 | 3.54 | 3.87 | 4.95 | 1.89 | no |
| A:17 Dual Gates | arp | 3.57 | 4.70 | 4.70 | 4.70 | 3.04 | 3.34 | 1.66 | no |
| A:84 Vox J3 | organ | 8.44 | 1.40 | 1.40 | 1.40 | 11.25 (1 note) | n/a | 9.85 | **yes** |
| A:54 B3 Shade | organ | 7.27 | 5.01 | 5.01 | 5.01 | 6.01 | n/a | 2.26 | no |

MEASURED, one clip each. Dual Gates scores 3.57 for Transkun here against 13.01 in [dettato-trial](dettato-trial.md) because this binary includes the Dual Gates fixes merged since (PRs 944 and 946); do not compare across the two notes. Dettato's velocity has no effect on the three synth and organ clips (equal to the digit, as in the trial; not investigated).

### 2.1 Note-independent arp metrics

| Clip, source | Period hw / emu s | Phase lag s (emu - hw) | Envelope corr |
|---|---|---|---|
| Boxxx, consensus | 0.54 / 0.53 | -0.02 | 0.30 |
| Boxxx, Transkun | 0.54 / 0.08 | -0.02 | 0.31 |
| Boxxx, held keys | 0.54 / 0.08 | +0.13 | 0.14 |
| Dual Gates, Transkun | 0.12 / 0.25 | 0.00 | 0.45 |
| Dual Gates, Dettato | 0.12 / 0.25 | -0.12 | 0.46 |
| Dual Gates, consensus | 0.12 / 0.25 | 0.00 | 0.50 |
| Dual Gates, held keys | 0.12 / 0.12 | -0.12 | 0.41 |

The hardware Boxxx period 0.54 s is the program's quarter note at 112 BPM (0.536 s); the envelope smoothing (3 frames) was chosen on this clip (EMPIRICAL, one clip: unsmoothed it reads 1.07 s). Only the consensus stream makes the emulator pulse at the same period (0.53 s); with Transkun or held keys the emulator envelope read 0.08 s, which is exactly the lower end of the search range (`PERIOD_RANGE_S`). **Review correction:** the first version of `envelope_period` accepted the edge lag as a peak, so a 0.08 s reading can mean "no pulse found" and not "dense retriggering" (the earlier explanation, the layers' arpeggiators retriggering on every note start, is a HYPOTHESIS and is not supported by this number). The function now returns None unless an interior autocorrelation peak exists (`test_envelope_period_is_none_without_a_pulse`); the two 0.08 s Boxxx rows and the table were not recomputed (the emulator WAVs were not kept), so read them as "no period". Dual Gates: the hardware reads 0.12 s, the emulator 0.25 s for every source except held keys (0.12 s); the 274 BPM arp rate gives 0.219 s per step, so the 0.12 s hardware pulse is about half a step (HYPOTHESIS: the gate pattern; not checked). Correlations of 0.14 to 0.50 are low everywhere: the metric says "rhythm roughly aligned", not "matched".

Band deltas on stable-key frames are in the results JSON (`stable_band_deltas`, Boxxx 87 keys, Dual Gates 25 keys). Dual Gates shows brilliance +12.2 to +20.1 dB relative (emulator brighter) for every source; Boxxx varies by source (presence +0.5 to +12.1 dB), which is the source dependence these packs are meant to expose.

## 3. Reading

1. **The held-key replay is within the spread of the transcribed ones, not clearly better.** Boxxx 4.95 against 5.43 (Transkun) and 3.54 to 4.81 (Dettato); Dual Gates 3.34 against 3.57 (Transkun) and 4.70 (Dettato): lower than Transkun on both clips (by 0.2 to 0.5), higher than the best Dettato or consensus replay on Boxxx (by 1.1 to 1.4). Its phase lag is the largest (+0.13 s Boxxx, -0.12 s Dual Gates), and on Dual Gates it is the only source where the emulator rhythm (0.12 s) matches the hardware. With 25 and 87 confirmed notes and one run per clip this is MEASURED but not a verdict.
2. **The two-source consensus (Transkun and Dettato) gave the lowest Dual Gates score (3.04) and the only Boxxx period match (0.53 s) in the first run, but that does not hold up in the three-source run of s7**: there the three-source consensus scores 4.91 on Dual Gates and 5.15 on Boxxx, worse than the best raw source on both (Transkun 3.57, Dettato 4.32). Two consensus definitions, two clips, one run each: do not read either as "the most stable arp replay". On Vox the two-source consensus collapses to one note: Transkun and Dettato disagree by an octave on 35 notes (the trial saw this: onset F1 0.805 without pitch, 0.026 with). A consensus needs an octave vote first (pitch-class agreement, then pick the octave the spectrum supports); not built.
3. **Range per clip is the useful output.** Vox spreads 9.85 points (unreliable), B3 Shade 2.26, Boxxx 1.89, Dual Gates 1.66. A claim about a clip should quote the range, not one source.
4. **Spread under 3 does not mean the notes are right**: all sources share the same engine and the same score, so it bounds only the note-source effect, not the engine gap (the 3 point threshold is ASSUMED).

## 4. Implications

- For arp clips use `consensus` or the range; do not use note F1; do not use a single transcriber's note stream as "the keys".
- For organ clips quote Dettato and Transkun both; Vox needs the octave question settled before any number is used.
- The Dettato velocity option matters for pianos (the trial) and nothing here.
- This does not replace a ground truth (OQ62), and does not revive the Transkun adapters (D113).

## 5. Follow-ups

- Octave vote in `consensus` (pitch-class match plus spectral check at the candidate octaves), then redo Vox.
- Dual Gates rhythm: why the hardware pulse is 0.12 s against 0.25 s (gate pattern or arp rate), with the held-key replay.
- More confirmed keys (only 25 on Dual Gates, 19 on Vox, 15 on B3 Shade): a longer fingertip pass.
- Run the pack and range over all 14 trial clips; only four were done.

## 6. Reproduce

```powershell
python tools/clip_prep.py pack --clip zq_boxxx --program-json boxxx.json --confirmed confirmed.json --stream transkun=tk.json --stream dettato=dt.json --held-out held.json --out pack.json
python tools/emu_vs_hw.py --video z0UQuhlwkWI.mkv --backup <backup>.ns4b --ns4 target/release/ns4.exe --spec spec.json --workdir W --events-from dettato:.reference/dettato-trial/out --dettato-velocity quantile --out res.json
python tools/clip_prep.py report transkun=res_tk.json dettato=res_dt.json
```

## 7. Three-way run: Transkun, Dettato, MuScriptor and the pack (14 clips)

Checked 2026-12-19. Added on request: does the pack beat the best single source? Same 14 clips, same engine (ns4 from origin/main 8dac58e02). MuScriptor medium (CC BY-NC weights, local install, drums dropped) has no velocity, so **every source replays at uniform velocity 88**. Gap score, lower is better, one run per clip and source. Numbers: `data/clip_prep_three_way.json`. Pack = `consensus` (a note two of three sources agree on, same pitch, onset within 50 ms) and, on the two arp clips, `held_keys`.

| Clip | Type | Transkun | Dettato | MuScriptor | Consensus | Held keys |
|---|---|---|---|---|---|---|
| felt | key | 2.78 | 3.53 | 2.27 | 3.72 | |
| white | key | 0.93 | 0.98 | 1.00 | 0.90 | |
| pearl | key | 1.98 | 1.59 | 1.45 | 1.98 | |
| midnight | key | 3.04 | 2.90 | 3.37 | 3.11 | |
| velvet | key | 1.18 | 1.23 | 1.50 | 0.98 | |
| shimmer | key | 2.92 | 2.74 | 3.15 | 2.66 | |
| a11 | key | 3.48 | 2.99 | 3.59 | 2.89 | |
| b3_oldforest | key | 5.73 | 7.51 | 8.71 | 5.63 | |
| b3_chords | organ | 3.64 | 6.11 | 4.46 | 2.40 | |
| b3_jazz | organ | 10.43 | 8.88 | 6.38 | 8.87 | |
| b3_shade | organ | 7.27 | 5.01 | 4.67 | 6.30 | |
| vox | organ | 8.44 | 1.40 | 4.18 | 3.31 | |
| dualgates | arp | 3.57 | 4.70 | 5.85 | 4.91 | 3.34 |
| boxxx | arp | 5.40 | 4.32 | 5.33 | 5.15 | 4.91 |
| **mean / median** | | 4.34 / 3.52 | 3.85 / 3.26 | 3.99 / 3.88 | **3.77 / 3.21** | |

Boxxx onset F1 at 50 ms against the 87 fingertip-confirmed keys (with pitch / pitch ignored): Transkun 0.140 / 0.209, Dettato 0.077 / 0.193, MuScriptor 0.095 / 0.171, consensus 0.143 / 0.198. The held-key stream scores 0.926 only because it is built from those 87 notes (circular, not reported as a result). F1 against pressed keys on an arp clip is a diagnostic here, not a score (the hardware arpeggiator makes the onsets).

Pairwise onset F1 between sources (agreement matrix, per clip) is in the JSON. Examples: Vox Transkun-Dettato 0.026, Dettato-MuScriptor 0.583, MuScriptor-consensus 0.864; the three sources agree best on the simple key clips and worst on the organs.

**Does the pack beat the best single source?**

- **Against a fixed source, a little:** consensus has the lowest mean (3.77) and median (3.21). It scores lower than Transkun on 10 of 14 clips, MuScriptor on 10, Dettato on 7 (a 7-7 split). Its mean edge over Dettato (0.08) rests on one clip (b3_chords, -3.71); without it Dettato is ahead (3.68 against 3.88).
- **Against the best raw source per clip, no.** That choice is an oracle (mean 3.16). With a 0.25-point margin (ASSUMED, one run per clip) the pack wins on **1 of 14** (b3_chords, -1.24).
- **Where it does not help:** Vox (3.31 against Dettato 1.40; the three sources disagree on octaves and consensus follows MuScriptor), b3_jazz (8.87 against MuScriptor 6.38) and b3_shade (6.30 against 4.67; consensus keeps 42 of about 70 notes), felt (3.72 against 2.27), Boxxx and Dual Gates (held keys 4.91 and 3.34 against Dettato 4.32 and Transkun 3.57). On simple key clips the three sources agree and the pack changes little (spread 0.07 to 1.3).
- **Spread flag:** raw spread above 3 flags only Vox (7.04) and b3_jazz (4.05). Four more clips sit at 2.3 to 3.0 (Dual Gates 2.28, b3_chords 2.47, b3_shade 2.60, b3_oldforest 2.98) and are not flagged; whether a threshold relative to the score would fit better is a HYPOTHESIS (the 3 points are ASSUMED, nothing here tests the threshold).

Reviewed by Antigravity (gemini, read-only) on the JSON and code; it recomputed the means, medians and win counts above and raised three points, applied in this PR: the octave-conflict count was order dependent and over-counted (now each note is paired once and notes that matched elsewhere never count), `verdict` needed a margin (`WIN_MARGIN`), and the held-key F1 is circular (marked).

Conclusion: the consensus has the lowest mean gap score (3.77), not the best score per clip. Its mean edge is small (0.08 below Dettato, 0.22 below MuScriptor) and reverses against Dettato without b3_chords (3.88 against 3.68), so the data support "no worse than the best single source on average", not "steadier" (stability across clips was not measured). No source wins everywhere (Dettato best on Vox and Boxxx, MuScriptor on felt, b3_jazz and b3_shade, Transkun on b3_chords and b3_oldforest), so the useful output stays the range per clip across sources, with the best source taken only after an A/B on that clip. MuScriptor is CC BY-NC, so it stays a research input.

## 8. Speech gate (DSoundman drawbar clip)

Checked 2026-12-19. The DSoundman drawbar clip `SuilmCpKeps` (185 to 215 s, instructor holds one C4 and talks; `dsoundman-course-organ-piano.md` s2): Transkun wrote 0 notes, Dettato (CPU) wrote a `voice` track of 69 notes (median 0.12 s, MIDI 46 to 63, the speech), 43 drum hits and no sustained C4. `clip_prep.gate_speech` runs on every source stream before consensus: notes on a `voice`/`vocals`/`singing` track are dropped on all clip types, notes shorter than 0.15 s are dropped on organ clips, and `speech` is flagged at 10 or more voice notes (both numbers ASSUMED; the 0.15 s sits above the measured 0.12 s speech median). Drums were already dropped in `dettato_events`. Run on the real Dettato MIDI: 69 notes in, 0 out, `speech: true`; the clip is a note-free check (known single note and drawbar states, `tools/dsm_partials.py`), not a transcription score. Tests: `test_gate_speech_*`, `test_build_pack_gates_streams_and_flags_speech`.

**Review correction (2026-12-19).** The first version of the length test dropped every note under 0.15 s on organ clips before anything else. On the trial clips that removes 383 of 393 Transkun notes on B3 Chords n Solo (97 %, Leslie re-triggers of held keys), 50 of 60 on B3 Jazz Split, 66 of 90 on B3 Shade and 18 of 32 on Vox (Dettato: 66 of 150, 10 of 35, 33 of 71, 20 of 45; counted from the committed Transkun stream and the local Dettato MIDI). It now joins same-key re-triggers (`note_offsets.merge_retriggers`, 0.3 s gap) before the length test, so only isolated short notes go (tests `test_gate_speech_keeps_a_leslie_retriggered_organ_key`, `test_gate_speech_still_drops_isolated_short_organ_blips`). **The s7 table was computed before this gate existed; the gated organ streams were not re-rendered, so the organ and consensus rows of s7 may change** (not measured). Whether 0.15 s also removes real staccato organ notes is untested. Not done: an audio speech/music classifier for clips whose transcriber has no voice track.
