# Vox residual and FX core 2: a second lane copy at strip `+0x8C` closes 6.0 of the 6.2 dB (mechanism ASSUMED)

Checked: 2026-12-16.

Sources: `lle_golden --scenario pno-key --ticks 12000 --wav` (release build of this branch, `CARGO_BUILD_JOBS=2`) on the local OS v1.66 directories `C:/tmp/voxrun` (Vintage Vox J3) and `C:/tmp/lledir5` (B3 Old Forest); aids `NS4_LLE_FX_INSTALL=1000,25`, `NS4_LLE_CORE_ALIAS`, `NS4_LLE_STRIP_TX`, `NS4_LLE_CC`, `NS4_LLE_FX_DUP`, `NS4_LLE_DM_DUMP` (all existing, opt-in); held-window convention of [lle-amp-stage](lle-amp-stage.md) addendum 9 (mono, 0.0875 to 0.2375 s after first sound 0.0625 s, DAC = host `x` + 6.02 dB); clip-equivalent levels of addendum 10 and 11 (B3 -27.4, Vox -31.6 dBFS DAC). Numbers only, no firmware bytes (D20, D128).

Question: what fills the FX core 2 strip and the Vox 6.2 dB residual of [audio-remaining](audio-remaining.md) row 25 (LLE +10.3 dB short on PNO1: 4.15 dB swell word, 6.2 dB residual), and can the distance be closed without hardware.

## Method

Reproduced the addendum 12 and 13 runs, then added one variant: the lane copied to strip `+0x8C` of FX core 1 (`NS4_LLE_FX_DUP=0x68,0x8c`), which is the strip slot where FX core 2 stores its output (addendum 7, finding 21: `DM(0xC03D7)` of FX2 is `0x0A0B00C8` / `0x0A0C0248` = Core 1 `DM(0xB00C8)` / `DM(0xC0248)`, strip `+0x8C` of the two sets). Swell pedal at 127 through the ARM (`NS4_LLE_CC=4:127:800`), the value the clip equivalent assumes.

## Results

| # | Run (Vox J3 unless noted) | host `x` held RMS | DAC terms | against clip-equivalent | Status |
|---|---|---|---|---|---|
| 1 | base (pedal 100 boot word) | -48.04 | -42.02 | -10.4 | EMPIRICAL (reproduces addendum 11) |
| 2 | `CC 4 = 127` | -43.88 | -37.86 | -6.3 | VERIFIED (swell law, +4.15 dB) |
| 3 | `CC 4 = 127` + FX2 fed with the lane (addendum 13 route) | -27.81 | -21.79 | +9.8 | EMPIRICAL |
| 4 | `CC 4 = 127` + lane copied to `+0x8C` of FX1 | -37.93 | **-31.91** | **-0.3** | EMPIRICAL |
| 4b | `CC 4 = 127` + FX2 fed with the lane, **FX2's real output** copied from `DM(0xB00C8)` to FX1's read set `0xC0248` (`NS4_LLE_DM_COPY=fx1:b00c8:fx1:c0248:8`, alias `fx2:fx1:0A000000`, `STRIP_TX` also to `fx2`); FX1 alone | -38.01 | **-31.99** | -0.4 | EMPIRICAL (firmware only: equals run 4 within 0.1 dB) |
| 5 | B3 base | -29.81 | -23.79 | +3.6 | EMPIRICAL |
| 6 | B3 + lane copied to `+0x8C` | -26.02 | -20.00 | +7.4 | EMPIRICAL |

1. **Addendum 13's overshoot is a harness artefact.** In run 3 the `fx1` WAV is unchanged (-43.88 held, identical to run 2) while the host WAV is 16 dB higher, so the host of that run carries a term FX1 does not: the harness adds FX2's output after FX1's master multiply (`0.1866`, -14.6 dB). On hardware FX2 stores into FX1's strip `+0x8C` (VERIFIED, addendum 7) and so passes the master. Run 3 therefore tested the wrong summation point, and "FX2 at unity overshoots by +5.6 dB (Vox) and +15.5 dB (B3)" does not exclude FX2.
2. **FX2 never reaches FX1 in the LLE, so the master-correct path is approximated by the strip copy.** With the alias `fx2:fx1:0A000000` FX2's output pointer reads `0x0A0B00C8` (ping set) in every pass (dump at 12,000, 12,001, 12,002 ticks) while FX1 reads its strip from the other set (`0xC01BC`, where the harness writes the lane): FX2's words land in `DM(0xB00C8)` and FX1 never reads them. The two cores do not alternate in lockstep in the harness. An alias base chosen to map the ping pointer onto `0xC0248` gave no word in either set (the window is not an arbitrary offset). So the lane copy (run 4) is the stand-in for "FX2 returns a lane-level copy through FX1".
3. **Vox with the second copy lands 0.3 dB from the clip equivalent.** FX1 mixes `+0x8C` at the same weight as `+0x68`: two coherent copies give +6.0 dB (run 2 to run 4: -37.86 to -31.91). With the swell word at its boot value (pedal 100) the same variant reads -36.06, 4.5 dB under; the 4.15 dB swell term and the pedal position of the clip (ASSUMED 127) are unchanged and stay the larger uncertainty.
4. **B3 does not want the copy.** B3 already carries a second copy in the LLE: lane to host is -9.3 dB where the master alone is -14.6 (+5.3 dB, the gated unit stage `0xC2882`, gates open because `Edt_Com_kEffectsRvbGlobal == 1`, addenda 4 to 6). Adding `+0x8C` makes it +7.4 dB over the clip (run 6). Vox has the unit gates closed (target -0.05, per-program reverb) and no second copy. This is the structure: **two lane copies reach the output in both programs; B3's second copy is the global reverb unit stage, Vox's would have to be the FX core 2 return.** The B3 second copy is likely an artefact of the unit stage running with its stage weights at the strip default ([lle-strip-tx](lle-strip-tx.md) Implications, [lle-fx-stage-install](lle-fx-stage-install.md) round 23: the stages are stubs), so its level is not evidence of a unity second copy on hardware.
5. **What fills the FX2 strip is still not identified.** No loader receive list lands on FX2 strip `+0x68` (addendum 13); the ARM sends FX2 2,765 boot messages and no program word (addendum 14, reproduced: the `fx2` posts file stops at pass 106 in run 1). The only measurable statement is the consequence in finding 3.

## Firmware-only reading (owner rule: the LLE is the only oracle, clips are not evidence)

Run 4b is the firmware-only result: FX2 fed with the lane at unity (its measured behaviour, addendum 13) and its own stores routed into the strip slot FX1 reads puts FX1's output +5.87 dB above FX1 without it (-43.88 to -38.01 held `x`), through FX1's master gain. Run 4 (plain lane copy) agrees to 0.1 dB. The clip columns above are context only. What the firmware does not give is the feed: nothing in the loader lists or the ARM traffic puts the lane into FX2's strip, so the premise of run 4b is ASSUMED and the native core gets no flag (a native "FX2 return" would replicate a path whose input no firmware word shows).

## Native core

No native change. The native Vox default (D292, `K = 1.7`) is within +0.6 / -0.4 dB of the confirmed-note and Transkun-stream fits of the clips; the LLE side was the incomplete one (the brief of this lane says so too). A native flag that adds 6 dB would fit one clip and hide the cause (D290), so none is added. The default is untouched.

## Implications

- The Vox residual is no longer unexplained: 6.0 of the 6.2 dB are one more unity copy of the lane at FX1 strip `+0x8C`, which is where FX core 2 writes. Status of the mechanism: ASSUMED (strip slot VERIFIED, FX2 input and the reason Vox needs it, not B3, are not; B3 and Vox use two different second paths in the LLE).
- Row 25 of audio-remaining changes from "residual unknown" to "second copy at `+0x8C`, mechanism ASSUMED"; the remaining 0.2 dB and the clip pedal (ASSUMED 127) cannot be separated without a recording.
- Addendum 13's verdict ("FX2 is not shown to be the explanation") stands only as "FX2's own stages were fed at the wrong summation point".

## Follow-ups

- Make FX2's store reach FX1's read set in the harness (lockstep of the two cores' ping and pong select), then rerun with the real FX2 output instead of the lane copy; this is the test that would turn finding 3 from EMPIRICAL to VERIFIED.
- Decode which serial list or core 2 DMA gives FX2 its `+0x68` words, and why B3 (global reverb) does not need FX2.
- A single-note Vox recording with the pedal noted still settles the pedal and the last 0.2 dB.

Reproduce (local images only):

```bash
NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 \
  NS4_LLE_CC=4:127:800 NS4_LLE_FX_DUP=0x68,0x8c \
  lle_golden --dir C:/tmp/voxrun --scenario pno-key --ticks 12000 --wav OUT
```
