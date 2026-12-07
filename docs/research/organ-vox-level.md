# Vox output level: the organ side equals the real firmware lane; the remaining gap is downstream

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `lle_golden --dir C:/tmp/voxrun --scenario pno-key` (real ARM and SHARC images, Vintage Vox J3 EEPROM; setup by the lle-fx-chain session, PR 841 / `lle-fx-stage-install.md` rounds 34 to 40), `ns4 render-patch` (this branch, release), `tools/emu_vs_hw.py` (video `_zksT69H30c`, factory `.ns4b` v1.66, Transkun stream `piano_events_*.json`). Builds on [organ-vox-tone](organ-vox-tone.md), [organ-output-law](organ-output-law.md), [piano-receiver-scale](piano-receiver-scale.md), [organ-k-controls](organ-k-controls.md).
- **Question:** is the Vox level gap (RMS +4.9 dB with `K = 2.8` after the tone word) a missing organ stage, and what does the firmware say about the level word and the output stage gain?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Is there an organ-side level stage missing? | **No.** The native Vox bank times the ARM words equals the real firmware lane of PNO core 1: bank x swell word `0.6199` (pedal 100) x `1.6` x `1.3` reads **-33.45 dBFS +- 0.05** held RMS against the LLE lane **-33.45 dBFS** over the same window (within 0.05 dB, note 60, velocity 100, same program). The gain words are the ones in `output_level.rs` (`ORGAN_CHAIN_GAIN_WORD`, `ORGAN_SECOND_GAIN_WORD`, `swell_word`) | VERIFIED (run, test `the_vox_bank_times_the_arm_chain_words_and_boot_swell_is_the_real_firmware_lane`) |
| What the firmware does with the level | lane = bank x swell x 1.6 x 1.3; then the FX unit sums the lanes and sends them on the FX output path (`0.3732` of the lane in the engine's DAC reading, 0.1866 per float in the LLE host). No further organ gain word exists (the ARM write log has none, D106) | VERIFIED (run) for the lane, ASSUMED for the DAC reading |
| So what is `K = 2.8`? | A fit of everything between the lane and the recording: the FX chain of the program (amp, Mod 2, delay, reverb), the host / DAC scale, the pedal and volume of the performance, the recording gain. It is not an organ stage, which is why it cannot be derived and why the three engines need different values | EMPIRICAL |
| Level on the clip with the all-VERIFIED chain law (`--organ-level chain`, swell neutral) | Vox **-6.0 dB** (confirmed notes) and **-6.8 dB** (Transkun stream) under the clip; the two note sets agree within 0.8 dB. With `K = 2.8`: +4.9 / +3.9 dB. The Vox needs `K` = 1.59 (confirmed) and 1.79 (Transkun): **1.7 centres both within +-0.6 dB** | EMPIRICAL (one clip, two note sets) |

## 2. Method

```text
lle_golden --dir C:/tmp/voxrun --scenario pno-key --ticks 12000 --wav out     # lane = out/pno-key_12000_pno1.wav
ns4 store-program vox.ns4p vox_nofx.ns4p --organ-fx off
ns4 render-patch vox_nofx.ns4p --note 60 --velocity 100 --frames 24000 --hold 12000 \
    --tone-source vox --organ-level chain|firmware|legacy --wav core.wav
```

The lane: scenario `pno-key`, `--ticks 12000` (24,000 ticks = 1 s), no `NS4_LLE_*` route variable, Vintage Vox J3 EEPROM; note 60 velocity 100, on at tick 1500 (0.0625 s), off at 7500 (0.3125 s); `pno-key_12000_pno1.wav`, 43,402 Hz, 21,700 frames, L = R, first sound exactly at 0.0625 s, peak -24.25 dBFS. RMS by window (dBFS): 0.0875 to 0.2375 s after the first sound (0.15 to 0.3 s of the file) **-33.45**; the whole held note 0.0625 to 0.3125 s -33.61; the whole file 0 to 0.5 s **-36.60**. Core (no FX, no rotary, note on at 0): `legacy` (bank x baked swell word) -39.79 dBFS RMS over 0.0875 to 0.2375 s after the note-on; adding the two chain words (+6.36 dB) gives within 0.05 dB of -33.45 dBFS (test tolerance).

**-33.5 or -36.6?** Both are RMS of the same lane signal (same peak -24.2 dBFS): -33.45 is the held part, -36.60 the whole 0.5 s file including 62 ms of silence before the key and the release after it (a lower RMS by 3.2 dB of averaging). The like-for-like figure against the native held note is -33.45; the lle-fx-chain session's -36.6 (PR 847 route, `NS4_LLE_CORE_ALIAS`) is the whole-file RMS of this lane, so it does not disagree. `chain` -37.84 (words and FX path, swell neutral), `firmware` (`K = 2.8`) -26.69.

## 3. Level against the clips (`tools/emu_vs_hw.py --confirmed-only`, RMS dB, emulator minus hardware)

| Clip | default (before) | `firmware` (`K = 2.8`) | `chain` (verified words) | `K` needed | note |
|---|---|---|---|---|---|
| organ_vox, confirmed notes (tone word in) | +10.5 | +4.9 | -6.0 | 1.59 | this PR's evidence |
| organ_vox, Transkun stream (tone word in) | +10.4 | +3.9 | -6.8 | 1.79 | presence -8.2, brilliance -7.3 dB (notes are chatter) |
| organ_b3, `b3wheels` + routing | +0.9 | -2.8 | -13.4 | 3.9 | B3 tail / rotary drive open (OQ16) |
| organ_pipe | +1.4 | +1.4 (default) | -3.8 | 2.4 | clip also holds a synth; `chain` uses the Pipe weight mode of its own, so its offset is not `K` |

Band rows of the same runs (re RMS, so independent of the level law): Vox confirmed: sub -2.9, low -4.5, mid -3.0, presence +0.8, brilliance +3.1; B3 firmware: presence -19.0, brilliance -13.0; Pipe: presence -2.2, brilliance +0.2.

## 4. Default-flip blockers for Vox (D22)

| Blocker | State |
|---|---|
| Algorithm vs oracle | met (bank 0.16 dB, output stage golden, tone table bit exact) |
| Level | **organ side verified against the real lane; the lane to clip gap is not an organ stage.** Candidates for the owner: (a) flip with `Chain` (all verified, reads -6.0 / -6.8 dB), (b) flip with a Vox `K = 1.7` (EMPIRICAL, +0.6 / -0.4 dB), (c) keep `K = 2.8` (+4.9 / +3.9 dB) |
| Mapping program to engine | drawbar to setter value is identity (the Vox drawbar edit passes the raw value), slot map and tone table are listings; the ARM write of the tone pair is seen in the LLE (pass 298); not run through the ARM harness with a Vox edit |
| `render_hash` | a flip changes every Vox render; not done here |
| Attack | emulator 55 to 66 ms against 86 ms (the 3 / 17 / 47 tick timeline with an ASSUMED 1 ms tick) |
| Shape on the clip | presence / brilliance within 3.1 dB, mid -3.0, low -4.5, sub -2.9 re RMS |

## 5. Decision (D292, 2026-12-06)

The owner chose option (b): the Vox firmware path is the default (`ModelDefault` on `Vox` resolves to `ToneWheelSource::Vox` and the `Firmware` level law) with `VOX_BUS_GAIN = 1.7`, EMPIRICAL. `--legacy-vox` opts out. `render_hash` changes only on Vox programs. The chain-law gap to the clip (6.0 / 6.8 dB; 11.1 dB for the shared `K = 2.8`) stays open in OQ24.

## Implications

- Do not look for an organ output stage: the Vox lane is reproduced. The `K` of the three clips is a bundle of downstream and recording terms; for Vox the verified chain is 6 to 7 dB low and `K = 2.8` is 4 to 5 dB high.
- A per-model constant is a fit. If the owner wants the flip now, (b) is the smallest error; (a) needs no fit.

## Follow-ups

1. The 6 to 7 dB: run the Twin amp, Mod 2 and reverb stages in the LLE (lle-fx-chain, PR 841: the stage rows install inert stubs) and read the lane to host level for the program; the piano clips read -2 to -3 dB under the same path (D72), which would leave about 4 dB for the Vox program FX.
2. A Vox clip with the amp off, or a second Vox program, to separate the program FX from the recording gain.
