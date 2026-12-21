# Boxxx fix as the default: D22 re-run, the three regressing clips, boot recall (D363)

- **Checked:** 2026-12-21
- **Sources:** `main` at `944c6fb37` plus this branch (binary built with `cargo +1.100.0`, `CARGO_TARGET_DIR=target/ci1100`); `tools/synth_validate.py` (17 clips, variant `strip+st+tbl`, Part A 4K video `_zksT69H30c`, six Audible Genius lesson clips cut from three lesson videos, extracted with `ffmpeg -ac 2 -ar 48000`, rendered by `ag_synth` with `ladder_rate=1 osc_pre_filter=1` through `synth_validate.py --ag-extra`, section 2b); `program_sweep` over the 384 factory programs; `lle_engine_run` of PR 997 (binary of branch `agy/lle-synth-boot-recall`, read only, run on the local `llesy-noarpA` world); numbers in [boxxx_default_flip.json](data/boxxx_default_flip.json). Parents: [boxxx-kick-osc-pre-filter](boxxx-kick-osc-pre-filter.md), [boxxx-ladder-rate-default](boxxx-ladder-rate-default.md), [lle-boot-recall-ports](lle-boot-recall-ports.md) (PR 997).
- **Question:** the owner chose the Boxxx fix (exact Ladder24 pole, 0.25 oscillator constant ahead of the filter) after listening. Why do `sci_fi_80s`, `leaky_stabs` and `sweep_12db` regress under the D22 guard: a real error of the flagged path, or the metric? Does the core lack the low-frequency content that the LLE boot recall produces?

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | Guard, one build, `strip+st+tbl`, flags via `--extra` (Part A) and `--ag-extra` (AG): 17-clip 5-band mean **3.397 to 3.630 (+0.233, worse)**. By the letter of D22 the guard fails. Six clips move: `sci_fi_80s` 1.35 to 1.86, `leaky_stabs` 0.69 to 1.53, `sweep_12db` 1.50 to 1.72, `ag_zap_saw` 6.59 to 9.14, `filter_bank` 3.00 to 2.97, `phat_3osc` 2.67 to 2.54. The other 11 are identical. A first run measured the six AG clips without the switches (`ag_synth` could not set them), which gave +0.083; that number is withdrawn (section 2b) | EMPIRICAL |
| 2 | Attribution by ablation: **the rate alone** costs `leaky_stabs` (0.69 to 1.53); **the constant alone** costs `sweep_12db` (1.50 to 1.72) and `sci_fi_80s` (1.35 to 2.53, the rate pulls it back to 1.86). No clip is hurt by both | EMPIRICAL |
| 3 | The score (`emu_vs_hw.SCORE_BANDS`) leaves out the 8 to 20 kHz band. In that band the default is 14 to 26 dB under the hardware on the Ladder clips and the fix closes most of it: `sci_fi_80s` -23.4 to -4.7 dB, `leaky_stabs` -14.4 to -4.5, `phat_3osc` -14.6 to -5.9, `sweep_12db` -26.0 to -27.0 (no help). With the air band in, the 17-clip mean is **4.640 to 4.560 (better by only 0.080; `ag_zap_saw` air -6.4 to -14.8 dB costs 0.21 of the earlier 0.288)**; `sci_fi_80s` 5.02 to 2.34, `leaky_stabs` 2.97 to 2.02, `phat_3osc` 4.65 to 3.10, `sweep_12db` 5.59 to 5.93 | EMPIRICAL |
| 4 | `sci_fi_80s` and `leaky_stabs` are a metric blind spot, not a defect of the flagged path: the 5-band score changes by only +0.51 and +0.84 (the scored bands trade about 4.5 dB on `sci_fi_80s` and 3.2 dB on `leaky_stabs` in brilliance against presence) while an unscored band moves by 10 to 19 dB toward the hardware. The rate also makes `leaky_stabs` 2 to 3 dB brighter at 1.5 to 8 kHz, the known second error of [boxxx-ladder-rate-default](boxxx-ladder-rate-default.md) s1 to s4 (a fit of the D83 noise row at the 0.553 pole), not a pole error | EMPIRICAL |
| 5 | **`sweep_12db` is a real regression of the flagged path** (A:57, LP12, no ladder; its 6-band score also worsens 5.59 to 5.93 and the air band does not help). The constant lowers the drive of the stage filter by 12 dB, the clip gets darker (presence -1.8 to -3.3, brilliance -2.3 to -4.0) and 1.4 dB louder; the P rows were fitted with the constant after the filter. A level term restores it: `--synth-filter-gain` gives 1.51 (presence -2.8, brilliance -3.4). It looks like a fit-compensation of the P rows rather than a shape error, but that is not proven; no fix is landed without hardware evidence for a row (follow-up: refit its P row with a hardware recording) | EMPIRICAL |
| 6 | Oracle corrections on top of the new default do not help the three clips: noise row oracle `leaky_stabs` 2.67; `--synth-fw-adr-law` 1.93 / 2.35 / 2.96; `--synth-fw-env-law` 1.66 / 1.68 / 2.10 (`sci_fi_80s` / `leaky_stabs` / `sweep_12db`) | EMPIRICAL |
| 7 | 384 programs, new default against `--legacy-synth-ladder-rate --legacy-synth-osc-pre-filter`: 66 move by more than 0.01 dB RMS (19 by more than 1 dB, 6 by more than 3 dB: E/J3 Soul Lead +8.0, F/Glass Pad +6.4, D/Dramatic Opening +5.3, D/Mirror Image Pad +5.1, F/ZigZag Arp J3 +4.1, C/Gray Pad Whl +3.0), **no NaN, no Inf, no new or lost silence, no peak above 1.0, clipping set unchanged**, in both modes (default and `--firmware-all --firmware-routing`) | EMPIRICAL |
| 8 | Boot recall (PR 997, layer A alone, note 43 velocity 100, 0.167 s hold, arp off): LLE with `--keep-boot-ports` peaks at 40.0 Hz (63.6% of the energy below 60 Hz, peak -44.5 dBFS, RMS -54.8); the core new default peaks at 36.0 Hz (98.6% below 60 Hz, peak -41.1 dBFS, RMS -52.6); the core legacy default at 20.0 Hz (-38.5 dBFS). The core has the sub content the recall produces. The 10 ms RMS profile decays 17 dB over 160 ms in both. No core change | EMPIRICAL |

## 2. The guard, per variant (mean of 17, lower is better)

Columns: score / presence / brilliance / RMS (dB, emulator minus hardware, relative bands).

| Variant (all with `strip+st+tbl`) | `sci_fi_80s` | `leaky_stabs` | `sweep_12db` |
|---|---|---|---|
| core before (both off) | 1.35 / +2.0 / -0.4 / +1.8 | 0.69 / +0.8 / -0.5 / -7.1 | 1.50 / -1.8 / -2.3 / +3.0 |
| `--synth-ladder-rate` only | 1.35 / +0.8 / +1.9 / +1.5 | **1.53** / +2.0 / +2.7 / -6.7 | 1.50 |
| `--synth-osc-pre-filter` only | **2.53** / +3.1 / +2.8 / +0.8 | 0.69 | **1.72** |
| both (the new default) | 1.86 / +0.1 / +4.1 / +0.2 | 1.53 / +2.0 / +2.7 / -6.7 | 1.72 / -3.3 / -4.0 / +4.4 |
| both + `--synth-noise-row-oracle` | 1.86 | 2.67 | 1.72 |
| both + `--synth-fw-adr-law` | 1.93 | 2.35 | 2.96 |
| both + `--synth-fw-env-law` | 1.66 | 1.68 | 2.10 |
| both + `--synth-filter-gain` | 1.86 | 1.53 | **1.51** |

Air band (8 to 20 kHz, emulator minus hardware, relative): `sci_fi_80s` -23.4 to -4.7, `leaky_stabs` -14.4 to -4.5, `sweep_12db` -26.0 to -27.0. `--synth-p oracle` appended through `--extra` reproduced the new default exactly (the variant's own `--synth-p table` wins), so it is not a result.

## 2b. The AG clips (CodeRabbit finding, fixed)

`ag_synth` builds a bare `SynthLayer` and had no key for the two switches, so the first guard run rendered the six AG clips (`ag_blip_saw`, `ag_blip_square`, `ag_zap_saw`, `ag_supersaw_0/3/10`) with both off on the new side too. Now `ag_synth` reads `ladder_rate=1` and `osc_pre_filter=1` (default off, older records unchanged) and `synth_validate.py run --ag-extra key=value` passes them. Same build, same windows (`strip+st+tbl`, `--only` the six AG clips):

| AG clip | before | both on | what it measures |
|---|---|---|---|
| `ag_blip_saw`, `ag_blip_square`, `ag_supersaw_0/3/10` | 5.31 / 3.29 / 6.07 / 5.56 / 4.93 | identical | no stage filter in play (filter off or the layer path does not read the switches) |
| `ag_zap_saw` (Pure Saw, LP24 415 Hz, Res 1.0, Env Amt 7.7) | **6.59** | **9.14** | LP24 stage filter: presence +1.7 to -2.8, brilliance -2.9 to -11.3, air -6.4 to -14.8, RMS -1.6 to +6.9 dB |

`ag_zap_saw` is a fourth real regression, the same kind as `sweep_12db`: the constant lowers the drive of a non-ladder stage filter by 12 dB and the clip gets darker and louder. Not tested with `--synth-filter-gain` (no `ag_synth` key); the same P-row refit follow-up applies. Mean over the 11 Part A clips alone: 2.364 to 2.492 (+0.128); over the six AG clips: 5.292 to 5.717.

## 3. Boot recall against the core

`ns4 convert` of `Program/Bank A/Boxxx.ns4p` with `section_enable_i = 1`, layers B and C off, layer A arp off; `ns4 render-patch --notes 43 --velocity 100 --hold 8000 --frames 12000`. The LLE side is `lle_engine_run --dir llesy-noarpA --ticks 6000 --note-on 1500:43:100 --note-off 5500:43 --volume 127 --synth-tap`, with and without `--keep-boot-ports`. Hann FFT of the whole file.

| Render | Peak dBFS | RMS dBFS | Peak Hz | below 60 Hz |
|---|---|---|---|---|
| LLE `--keep-boot-ports` | -44.5 | -54.8 | 40.0 | 63.6% |
| core new default | -41.1 | -52.6 | 36.0 | 98.6% |
| core `--legacy-synth-ladder-rate --legacy-synth-osc-pre-filter` | -38.5 | -50.6 | 20.0 | 98.9% |
| LLE without recall (this run, boot log of the world) | -62.9 | -74.5 | 96.0 | 9.8% |

10 ms RMS (dB) from the note on: LLE -50 -48 -50 -50 -51 -52 -52 -54 -57 -57 -57 -58 -62 -62 -61 -64 -66; core -72 -56 -51 -46 -44 -46 -51 -51 -52 -56 -56 -53 -57 -59 -60 -61 -61. Both ring below 100 Hz at 6 to 9 dB over the rest and decay about 17 dB in 160 ms. The core is 3.4 dB higher at the peak and 2.2 dB at RMS; its energy is more tightly at the bottom (98.6% against 63.6% below 60 Hz), the LLE has a wider ring. The no-recall LLE row differs from the broadband 2,655.7 Hz row of PR 997 (the world here carries its boot log); it is listed for completeness, not used. Not like-for-like with the hardware full-mix clip (50.2 Hz, 30.7% below 60 Hz). The full-file `120 to 400 Hz` gap of the LLE (-8.8 dB against -58.5) is a 0.25 s window effect of a 10 ms ring-up; it is not in the 10 ms profile.

## Implications

- The two switches are the default: the structure is VERIFIED, the regression is explained (rate and `leaky_stabs`: a row fitted at the wrong pole; constant and `sweep_12db`: rows fitted at the wrong drive; the 5-band score cannot see the air band that the fix improves by 10 to 19 dB).
- The D22 mean by the letter fails by 0.233 (four clips lose: `sci_fi_80s`, `leaky_stabs`, `sweep_12db`, `ag_zap_saw`); this is recorded as an exception in D363 under the owner's approval after listening.
- Boot recall needs no core change.

## Follow-ups

- Refit the P rows of `sweep_12db` (Shape Square, Pure Saw LP12) and the noise row with the constant ahead of the filter, with a hardware recording of one note (the recording in [boxxx-ladder-rate-default](boxxx-ladder-rate-default.md) s5).
- Decide whether `SCORE_BANDS` should include the air band for later guards (it rebases every past D22 number).
- The full-mix boot-recall comparison with layers B and C stays with PR 997's follow-ups.
