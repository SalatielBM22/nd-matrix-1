# B3 brightness against the hardware clips: the D225 default against `--legacy-b3`

- **Checked:** 2026-12-20
- **Sources (local, never committed):** the Part A video `_zksT69H30c`, the factory backup v1.66, `tools/emu_vs_hw.py` with `docs/research/data/emu_vs_hw_b3_d225_brightness.json` (results next to it as `_results.json`), the merged Transkun stream (`--events-from transkun --merge-gap 0.3`); read: [D225](../DECISIONS.md#d225-organ-presence-gap-re-run-on-the-merged-note-stream-b3wheels-stays-opt-in-flip-criterion-proposed), [b3-flip-decision](b3-flip-decision.md), [organ-presence-rerun](organ-presence-rerun.md), [organ-hf-gap](organ-hf-gap.md). Numbers only, no audio.
- **Question:** D225 (2026-12-17) made `B3Wheels` + `K` the B3 default and the B3 clip `B3 Chords n Solo` read 9 to 11 dB darker in 1.5 to 8 kHz. Is the default now further from the hardware in brightness over all B3 clips, what evidence did D225 use, and which part darkens?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Clips | three hardware clips use the B3 engine: `B3 Chords n Solo` (organ only), `B3 Old Forest` + spring reverb, `NS4 Palette` (B3 + piano + synth, the organ is not isolated). Vox, Farfisa and Pipe clips do not run the `B3Wheels` path | VERIFIED (specs) |
| Brightness against the hardware | **the clips disagree.** Chords n Solo: the default is 9 to 11 dB darker than `--legacy-b3` (presence -12.2 against -3.0, brilliance -9.5 against +1.3 dB re RMS, score 7.57 against 4.04). Old Forest: the default is closer (presence +4.9 against +6.7, brilliance +5.1 against +8.5, score 4.23 against 5.52; both over the hardware). Palette: tie (1.32 against 1.09, presence +1.0 / +1.2, brilliance +1.2 / +1.1) | VERIFIED (run, s2) |
| D225 evidence | the flip table (`tools/b3_flip_table.py`, [b3-flip-decision](b3-flip-decision.md)) compared 16 B3 programs, one note C4 velocity 100, with the LLE `pno1` lane (level and 2 to 8 kHz share); **no hardware clip** ("recordings of the hardware are not used"). The 2026-11-22 hardware criterion of D225 (`bw+r+l` within 3 dB at presence and brilliance, score no worse than Legacy on both clips) was **not met** on Chords n Solo (7.22 against 4.04, presence -10.9, brilliance -9.0) and on Old Forest only its score requirement was met (4.38 against 5.52): its presence (+5.2 dB) and brilliance (+5.4 dB) exceed the 3 dB limit, so the full criterion was met on neither clip. The owner approved the flip on 2026-12-17 on the LLE table with the open 2 to 8 kHz shortfall of the high-drawbar programs recorded as item 7 | VERIFIED (read) |
| Which part darkens (Chords n Solo, brilliance re RMS) | `K` and the layer level law together do 4.5 dB (default -9.5; `--organ-level legacy` gives `K = 1` and also changes the layer gain from `level^2` to linear `level`, 0.795 on this program, so this is a combined ablation, not K alone: -5.0) and the `B3Wheels` source the other 6.3 dB (`K = 1` -5.0 against legacy +1.3). `K` scales the wheel sum only, not the ASSUMED key click (the unscaled floor of b3-flip-decision finding 3), so a larger `K` lowers the click share | VERIFIED (run, s2) |
| Is the default further from the hardware | on one of three clips clearly (Chords n Solo, score +3.5), on one clearly closer (Old Forest, -1.3), on the mixed clip equal. **On the mean score the default is further** (4.37 against 3.55 over three clips; 5.90 against 4.78 over the two single-organ clips), but the sign differs per clip (Chords +3.5, Old Forest -1.3, Palette +0.2) and the mean is carried by Chords n Solo. So the default is measurably further from the hardware on average and the evidence is split by program | VERIFIED (numbers), reading ASSUMED |
| Smallest fix | **none applied.** The one candidate is making the key click follow `K` (`default-K1` shows the shape: Chords brilliance -5.0, Old Forest presence +8.4 against +4.9, so on this proxy it would help one clip and hurt the other; that is a hypothesis, not a measurement: `default-K1` removes K from the wheel sum, which only approximates scaling the click by K (the click is added after the sum, mod.rs, and the rack has a `tanh` drive that may be non-linear on this program), so the click-scaling candidate itself was not run); it would be fitted to a split pair. No opt-in is added until a third single-organ clip or the single-note B3 recording of [organ-hf-gap](organ-hf-gap.md) s3 follow-up 2 breaks the tie. D22: no default change without the owner | VERIFIED (run) |

## 2. Table

`emu_vs_hw.py`, merged stream, emulator minus hardware, dB re RMS (bands) and RMS dB. Variants: `default` (product, D225), `legacy-b3`, `default-K1` (`--organ-level legacy`: the `B3Wheels` source without `K`), `legacy-b3-K` (`--legacy-b3 --organ-level firmware`).

| Clip | Variant | sub | low | mid | presence 1.5-3k | brilliance 3-8k | air | RMS | score |
|---|---|---|---|---|---|---|---|---|---|
| Chords n Solo | default | +12.9 | +0.1 | +3.2 | -12.2 | -9.5 | +16.4 | -0.7 | 7.57 |
| | legacy-b3 | +10.4 | -1.4 | +4.1 | -3.0 | +1.3 | +15.6 | +3.5 | 4.04 |
| | default-K1 | +12.8 | -0.0 | +3.1 | -10.0 | -5.0 | +25.2 | -7.4 | 6.19 |
| | legacy-b3-K | +10.4 | -1.4 | +4.1 | -3.0 | +1.3 | +15.6 | +1.5 | 4.04 |
| Old Forest + spring | default | +5.8 | -2.2 | -3.2 | +4.9 | +5.1 | +6.8 | +0.1 | 4.23 |
| | legacy-b3 | +1.2 | -6.5 | -4.6 | +6.7 | +8.5 | +7.0 | +4.3 | 5.52 |
| | default-K1 | +4.5 | -3.8 | -4.7 | +8.4 | +4.5 | +13.9 | -6.9 | 5.19 |
| | legacy-b3-K | +1.2 | -6.5 | -4.6 | +6.7 | +8.5 | +7.0 | +4.3 | 5.52 |
| NS4 Palette (mixed) | default | -3.8 | -0.2 | -0.5 | +1.0 | +1.2 | +2.5 | -2.5 | 1.32 |
| | legacy-b3 | -2.9 | -0.2 | -0.0 | +1.2 | +1.1 | +4.1 | -1.9 | 1.09 |

(`--organ-level firmware` leaves the `--legacy-b3` bands of the two single-organ clips unchanged and only moves their RMS: the legacy float path keeps its own level. On the mixed Palette clip the bands do move a little, presence +1.2 to +1.0 and air +4.1 to +2.5 dB, because the piano and synth share the mix.) The mean scores quoted above are `(7.57 + 4.23 + 1.32) / 3 = 4.37` and `(4.04 + 5.52 + 1.09) / 3 = 3.55`.

## 3. Flip check, 2026-12-21: the candidate is `--legacy-b3`, the D22 bar fails

The 2026-12-21 "pode fazer flip" covered a list of opt-in defaults; for B3 brightness the only non-default switch is `--legacy-b3` (the pre-D225 float path), because `B3Wheels` + `K` has been the default since D225. Flipping means making `--legacy-b3` the default again and turning D225 into the opt-in. Re-running the command above with a release `ns4` of `origin/main` (`5f2bd7df0`) reproduces every cell of s2 (all 12 rows, same scores).

| Clip | default (D225) | candidate `--legacy-b3` | candidate minus default | D22 bar (0.3 score) |
|---|---|---|---|---|
| B3 Chords n Solo | 7.57 | 4.04 | -3.53 (better) | pass |
| B3 Old Forest + spring | 4.23 | 5.52 | +1.29 (worse) | **fail** (4.3 times the bar) |
| NS4 Palette (mixed) | 1.32 | 1.09 | -0.23 | pass |
| Mean of 3 | 4.37 | 3.55 | -0.82 (better) | |
| Mean of the 2 single-organ clips | 5.90 | 4.78 | -1.12 (better) | |

Guard: the 17-clip `tools/synth_validate.py` set holds only synth and Audible Genius synth clips (no organ layer); `legacy_b3` is read only by the organ layer, so its delta there is zero by construction (not re-run). No 384-program sweep was run: no default changed.

Result: the candidate wins the mean and Chords n Solo, loses Old Forest by 1.29, so D22 forbids the flip. `--legacy-b3` is also 3.9 to 4.1 dB louder than the default on both single-organ clips, so an A/B listening of default against candidate is not level matched (C, the hardware, is matched to B). Listening folder (local, never committed): `C:\tmp\b3-brightness-listen`, for Chords n Solo and Old Forest: A = default, B = `--legacy-b3`, C = hardware at the level of B.

## Implications

- The "darker than the hardware" reading holds for Chords n Solo and not for Old Forest; one score per clip cannot decide a default. D225's hardware criterion was not met on the clip that now reads dark, so the flip rests on the LLE lane comparison (a lane that has no click and no FX, [organ-hf-gap](organ-hf-gap.md)).
- For the owner: if the Chords clip is the reference for solo registrations, `--legacy-b3` is closer to the hardware on brightness by about 8 to 9 dB (brilliance: default 9.5 dB below, legacy 1.3 dB above, so 8.2 dB closer; presence 12.2 against 3.0 dB below, 9.2 closer; the two renders differ by 10.8 and 9.2 dB); if Old Forest, the default is. A per-registration split (high drawbars bright) would need a hardware recording with known drawbars.

## Follow-ups

1. A single-note B3 recording (drawbars, percussion and Leslie off) to separate the click, `K` and the source.
2. Third single-organ B3 clip with a known note set.

Reproduce (use a `ns4` built from this branch: a binary from before `--organ-key-click` ignores the flag and would render click-on under a click-off label; `organ-hf-gap.md` s3 variants have the same requirement):

```bash
uv run python tools/emu_vs_hw.py --spec docs/research/data/emu_vs_hw_b3_d225_brightness.json --video <Part A .webm> --backup <factory .ns4b> --ns4 <release ns4> --workdir <scratch> --events-from transkun --merge-gap 0.3
```
