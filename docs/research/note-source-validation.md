# Note-source validation: frozen split and paired bootstrap

Checked: 2026-12-19.
Sources: [dettato-trial](dettato-trial.md) (14 clip scores, noise floor), `tools/note_source_eval.py`, `docs/research/data/validation_split.json`, scores of `tools/emu_vs_hw.py` kept in the local `.reference/dettato-trial/work/scores_all.json` (not committed).
Question: how do we decide that a note source (Transkun, Dettato, MuScriptor, a fine-tune) is better than another, given one render per clip and about 1.4 gap-score points of noise between sources?

## 1. Method

| Part | Choice | Status |
|---|---|---|
| Metric | gap score of the emulator render against the hardware clip (`emu_vs_hw.py`, lower is better). It needs no note labels, so every hardware clip with a program is an example | design |
| Split | by program kind (piano, organ, arp), never by note; per kind the clips with the lowest SHA-256 of `seed:clip` go to test (3 pianos, 2 organ, 1 arp); a kind keeps at least one dev clip; mixed programs (A:11) stay in dev | `test_split_*` |
| Frozen test part | `zq_b3_oldforest`, `zq_b3_shade`, `zq_dualgates`, `zq_midnight`, `zq_pearl`, `zq_shimmer`; tune only on the dev part | committed file |
| Comparison | per-clip difference A minus B, percentile bootstrap (10,000 resamples, 95 %, fixed seed) | `test_bootstrap_*` |
| Verdict | A better only when the interval excludes 0 **and** the mean beats the noise floor of its row | `test_verdict_*` |

Noise floors (EMPIRICAL, mean absolute score difference between sources of one clip, [dettato-trial](dettato-trial.md)): piano at one velocity 0.26, piano at its own velocities 1.42, non-piano 2.4. Compare sources at one velocity (88) first; velocity noise of the transcriber is then out.

Sample size (ASSUMED: normal approximation, paired differences, 5 % level, 80 % power, SD of a difference about 1.25 times the mean absolute difference), clips needed = 8 (sd / delta)^2:

| Row | SD of a difference | delta 0.5 | delta 1.0 | delta 1.5 |
|---|---|---|---|---|
| piano, one velocity | 0.33 | 4 | 1 | 1 |
| piano, own velocity | 1.75 | 98 | 25 | 11 |
| non-piano, own velocity | 3.0 | 288 | 72 | 32 |

## 2. First use: Dettato against Transkun on the 14 trial clips

Descriptive over all clips of a row (the split is not used for a decision, nothing was tuned). MEASURED by `note_source_eval.py compare`:

| Row | n | Mean (Dettato minus Transkun) | 95 % interval | Floor | Verdict |
|---|---|---|---|---|---|
| piano, velocity 88 | 6 | +0.02 | -0.23 to +0.34 | 0.26 | no difference |
| piano, own velocity | 6 | +0.49 | -0.78 to +1.96 | 1.42 | no difference |
| non-piano, own velocity | 8 | -0.89 | -3.06 to +0.98 | 2.4 | no difference |

This agrees with the trial's descriptive result (Dettato not better on pianos, ahead on some organ clips) and says the 14 clips cannot separate them either way.

## Implications

- A change of the note source below about 1.5 points on 14 clips at own velocity cannot be told from noise; use velocity 88 for pianos, where 0.5 points is detectable with a handful of clips.
- Non-piano rows need more clips than exist; report them as a range, not a verdict.
- Any fine-tune (D113 follow-up) is judged on the frozen test clips only, after tuning on the dev clips.

## Follow-ups

- More hardware clips (other videos) so the non-piano rows reach a usable n.
- Fingertip-confirmed notes for the piano clips, for onset F1 as a second metric.
- Re-run the table with the gated organ streams of `clip-prep.md` once that PR is merged.

Reproduce: `python tools/note_source_eval.py split kinds.json`, then `python tools/note_source_eval.py compare a.json b.json --split docs/research/data/validation_split.json --part all --row piano_uniform --only <clips>` with `{clip: score}` files from `emu_vs_hw.py`.
