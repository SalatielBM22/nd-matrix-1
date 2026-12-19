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

The hardware Boxxx period 0.54 s is the program's quarter note at 112 BPM (0.536 s); the envelope smoothing (3 frames) was chosen on this clip (EMPIRICAL, one clip: unsmoothed it reads 1.07 s). Only the consensus stream makes the emulator pulse at the same period (0.53 s); with Transkun or held keys the emulator envelope is dense (0.08 s) because the layers' arpeggiators retrigger on every note start. Dual Gates: the hardware reads 0.12 s, the emulator 0.25 s for every source except held keys (0.12 s); the 274 BPM arp rate gives 0.219 s per step, so the 0.12 s hardware pulse is about half a step (HYPOTHESIS: the gate pattern; not checked). Correlations of 0.14 to 0.50 are low everywhere: the metric says "rhythm roughly aligned", not "matched".

Band deltas on stable-key frames are in the results JSON (`stable_band_deltas`, Boxxx 87 keys, Dual Gates 25 keys). Dual Gates shows brilliance +12.2 to +20.1 dB relative (emulator brighter) for every source; Boxxx varies by source (presence +0.5 to +12.1 dB), which is the source dependence these packs are meant to expose.

## 3. Reading

1. **The held-key replay is not better than a transcribed one.** Boxxx 4.95 against 5.43 (Transkun) and 3.54 to 4.81 (Dettato); Dual Gates 3.34 against 3.57 and 4.70. Its phase lag is the largest (+0.13 s Boxxx, -0.12 s Dual Gates), and Dual Gates is the only source where the emulator rhythm (0.12 s) matches the hardware. With 25 and 87 confirmed notes this is a small sample, so MEASURED but not a verdict.
2. **The consensus set is the most stable arp replay** (Boxxx 3.87 and the only period match; Dual Gates the lowest score 3.04), but on Vox it collapses to one note: Transkun and Dettato disagree by an octave on 35 notes (the trial saw this: onset F1 0.805 without pitch, 0.026 with). A consensus needs an octave vote first (pitch-class agreement, then pick the octave the spectrum supports); not built.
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
