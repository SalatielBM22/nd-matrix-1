# B3 / Vox presence and the Vox default: what is left to port

- **Checked date:** 2026-12-22 (`main` @ `667382ef`).
- **Sources:** OS v1.66 update file (local, never committed, D20/D128), `ns4 inspect --verify --unpack` on its container, `tools/arm_vox_tone.py`, the `nord-core` library tests with `NS4_WAVE_TABLES`, and the notes linked below.
- **Question:** two roadmap items still ask for the Twin amp (type 289) port and for the Vox default. Does the native core still differ from the firmware there in a way that can be ported?

## 1. Status

| Item | State | Evidence |
|---|---|---|
| Twin amp, type 289 (drive `0x1228CF`, cabinet `0x122A1D`) | ported, on by default (`FirmwareFx::DEFAULT`) | [fx-type-map](fx-type-map.md) s10, s12: chain against the oracle 9e-4 of peak |
| Vox tone word (drawbar 9), the 1.5 to 8 kHz deficit | ported | D285, [organ-vox-tone](organ-vox-tone.md) |
| Vox firmware path as default organ source | flipped | D292 (owner approved); `--legacy-vox` opts out |
| Vox organ lane against the LLE | within 0.11 dB on 7 programs | D376, [organ-level-lle-grid](organ-level-lle-grid.md) |
| Vox level `K = 1.7` | `EMPIRICAL`, downstream of the organ lane | [organ-vox-level](organ-vox-level.md) |

No new code change follows. No default moves.

## 2. Checks run for this note

| Check | Result | Tag |
|---|---|---|
| `tools/arm_vox_tone.py` on `bank0_CODE.bin` against `vox_output::TONE_TARGETS` | 9 of 9 pairs equal; largest difference 5e-8, the precision of the tool's 7 decimal print | VERIFIED |
| `cargo test --release -p nord-core --lib` | 2641 passed | run |
| Same with `NS4_WAVE_TABLES=<update .exe>` | 2635 passed, 6 failed. The variable makes `synth_wave_bank` default to on, and those 6 option tests expect it off | run; the one inspected failure differs only in `synth_wave_bank` |
| `perc_env_oracle` and `swell_oracle` with the update file | 7 passed; percussion envelope max error 5.5e-4 (slow), 3.9e-4 (fast) | VERIFIED |

## 3. What stays open, and why it is not a port

| Gap | Blocker |
|---|---|
| Vox and B3 level against the hardware clips | no firmware word found that carries it ([audio-remaining](audio-remaining.md) rows 3, 25); needs a hardware capture |
| B3 presence on the clips | needs a known note set for the B3 clip, or a hardware recording ([organ-presence-rerun](organ-presence-rerun.md)) |
| Leslie on the firmware path | opt-in (`--leslie firmware`); other work is in progress on it |
| To Rotary (amp type 7) drive and EQ | no firmware or LLE word says what the firmware does ([amp-types-789](amp-types-789.md) s9) |

## 4. B3 level spread by program feature

D315 ([organ-level-per-engine](organ-level-per-engine.md), follow-up 2) asked which feature carries the B3 spread. Method: the 16 committed `chain_nofx_swell_minus_dac` values in [organ-level-census.json](data/organ-level-census.json), joined with `ns4 inspect --json` of the same factory programs (v1.66 bank). No new LLE run.

| Feature | Without: n, median, sd (dB) | With: n, median, sd (dB) |
|---|---|---|
| Rotary enabled | 1, -12.2, n/a | 15, -3.8, 5.8 |
| Percussion on | 10, -5.1, 6.4 | 6, -3.6, 5.2 |
| Vibrato on | 6, +0.9, 5.7 | 10, -5.6, 5.8 |
| Split | 6, -4.1, 5.4 | 10, -4.6, 6.4 |

`EMPIRICAL`: no feature removes the spread (the sd stays 5 to 6 dB on both sides). Vibrato has a large median difference (rotary differs more, with n = 1 on one side) at n = 16, so it is a lead to test on the same program with vibrato on and off, not a result. No code change.

## Implications

- Do not re-port the Twin amp or re-flip the Vox default from the older roadmap wording.
- A further presence change needs new evidence (hardware capture or a newly found firmware word), not a fitted EQ.

## Follow-ups

1. A single-note B3 and Vox J3 hardware recording to anchor `K` and the presence bands.
2. LLE lane against native on one B3 program with vibrato on and off (section 4).
3. Make the 6 option tests independent of `NS4_WAVE_TABLES` in the environment.
