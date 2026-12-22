# Vox residual and FX core 2: FX2's strip is never fed the organ lane (negative); a `+0x8C` copy would weigh +5.9 dB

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

## Loader evidence: FX2's strip is not fed with the organ lane (firmware only)

Checked 2026-12-16 on `core1_l2.bin` of `C:/tmp/voxrun/FX` (every descriptor word whose address lies in the FX1/FX2 strip windows; table below is word counts and addresses only). Core 1 words `DM(0xC0000 + o)` map to byte `0x28300000 + 4o`, `DM(0xB0000 + o)` to `0x282C0000 + 4o`; core 2 uses `0x28B00000` and `0x28AC0000`. VERIFIED by the descriptor scan (36 entries):

| list | core 1 | core 2 |
|---|---|---|
| strip 2D receive (`CFG 0x4064223`, 3 blocks of 0x28 words from `DM(0xC01BC)` / `DM(0xB003C)`) | `0x283006F0 / 0x28300790 / 0x28300830` and the `0x282C....` set | **none** |
| sampler frames, `+0x78` / `+0x82` (`0x...08D0`, `0x...08F8`, 10 words) | yes | yes |
| `+0xB4`, `+0xDC` (`0x...09C0`, `0x...0A60`, 21 words) | yes | yes |
| transmit blocks (`CFG 0x44225`) | yes | yes |

- No receive list of core 2 covers its strip `+0x00..+0x77`, so FX2's `+0x68` (`DM(0xC0224)` / `DM(0xB00A4)`) is never written by a DMA. The organ lane reaches FX1 `+0x68` through the third 2D block, which FX2 does not have. **Corrected 2026-12-22 (D482, [lle-fx-routing](lle-fx-routing.md)):** core 2's 2D receive descriptors do cover the strip with the odd wire words, FX2's `+0x68` included; it stays zero here because the transmitter's words 40..79 are zero.
- Nothing else writes it: with `NS4_LLE_CORE_ALIAS=fx1:fx2` (every FX1 store into the window) FX2's strip `0xC01BC..` and `0xC0224..` stay all zero over 12,000 ticks; the ARM sends FX2 no word after pass 106 (reproduced); FX2's input pointer `DM(0xC02C5)` is the local `0xC01BC` (`DM(0xC02C4..)` = `0xC0180`, `0xC01BC`, identical to FX1's).
- Reading: FX2 carries the sampler and extra inputs (`+0x78..`), not the organ lane. On an organ-only program it computes zeros (addendum 13's "inert") and returns nothing at `+0x8C`. Run 4b above put a lane into FX2 that the firmware never does; it measures what a fed FX2 would do, not what the real chain does.
- **Conclusion (firmware): FX core 2 does not explain the Vox residual.** The strip-copy runs stay as a probe of the `+0x8C` weight (+5.9 dB for a unity copy), and the Vox gap to the (non-firmware) clip equivalent is not closed by any firmware path found. NEGATIVE; no native flag, no default change.

## Native core

No native change. The native Vox default (D292, `K = 1.7`) is within +0.6 / -0.4 dB of the confirmed-note and Transkun-stream fits of the clips; the LLE side was the incomplete one (the brief of this lane says so too). A native flag that adds 6 dB would fit one clip and hide the cause (D290), so none is added. The default is untouched.

## Vox stage weights and the two remaining candidates (firmware only)

Checked: 2026-12-16. Sources: the same Vox J3 run as run 2 (`CC 4 = 127`, `NS4_LLE_FX_INSTALL=1000,25`, alias `pno1:pno2`, strip transmit, 12,000 ticks) with `NS4_LLE_DM_DUMP` of FX1 `0xC28D0:48`, `0xC2880:32`, `0xC04C0:16`, strip `+0xB4..` of both sets (`0xC0270:40`, `0xB00F0:40`) and a variant with `NS4_LLE_DM_POKE` at tick 1,500; held-window convention of [lle-amp-stage](lle-amp-stage.md) addendum 9. Numbers only (D20, D128).

Premise corrected: the harness does **not** leave the unit stage at a strip default. The ARM boot and recall stream the LLE replays posts the unit weights through the store wrapper (addendum 6, finding 17), so the dump below is the firmware's own value set. The stage pump (`0xC021D928 / DA80 / DC14`, [b3-leslie-pump-install](b3-leslie-pump-install.md)) installs the PNO core 1 chain rows, not the FX core 1 unit contexts, so it does not change them.

| # | Candidate | Real value in the run | Held `x` DAC terms | Contribution | Status |
|---|---|---|---|---|---|
| 7 | base (run 2) | gates closed | -37.86 | 0 | VERIFIED (reproduces run 2: host -43.88) |
| 8 | unit stage `0xC2882`, three unit contexts `0xC28D0 / 0xC28DF / 0xC28EE` | target `0xBD4CCCCD` = -0.05 (words `+1`, `+2`), state 0, coef `0x3F7EB851` = 0.995, weights `0x3F800000` (words `+7`, `+8`), source `0xC0458 / 0xC0460 / 0xC0468` | -37.86 | **0 dB** (`MAX(gate, 0) = 0`: the source is multiplied by a zero gate whatever the stage weights are) | VERIFIED (dump after 12,000 ticks, same as the store census of addendum 6) |
| 9 | the same ten target words poked to 1.0 at tick 1,500 (a probe the firmware never does) | gates open | -32.71 | +5.15 dB (peak +5.1) | EMPIRICAL (upper bound only; no firmware word opens it) |
| 10 | strip copy `0xC04C0` (copy of `+0xB4..`) | `0xC04C0..0xC04CF` all zero; strip `+0xB4..+0xDB` all zero in both buffer sets after 12,000 ticks | -37.86 | **0 dB** | VERIFIED (dump) |

- **Unit stage (candidate 1): closed on hardware too.** The target words are ARM posts, `1.0` when `Edt_Com_kEffectsRvbGlobal == 1` and `-0.05` otherwise (Vox), nothing else writes them (addendum 6). The weights the run holds are those posts, so there is no "real weight" left to find: a closed gate contributes 0 dB at any stage weight. If it were open (run 9) it would give +5.15 dB, but only by contradicting the posted target, so it cannot explain the residual either.
- **Strip copy `0xC04C0` (candidate 2): no producer.** It is a plain copy (no weight) of strip `+0xB4..`, the sampler/extra-input words (receive lists of both cores, loader scan above). The organ-only Vox feeds nothing there, so the copy is zero and the term is 0 dB. It is not a gain either.
- **LLE against native, firmware only.** The LLE with `CC 4 = 127` reads -37.86 held, the native `chain` variant -37.84 (addendum 11, finding 34): they agree to 0.02 dB. The "10.3 dB residual" is the distance to a non-firmware clip equivalent, so the firmware oracle shows no missing term: every firmware path found for the organ lane (FX1 `+0x68`, `+0x8C` fed by nothing, unit stage gated off, `0xC04C0` zero) is accounted for, and none adds level.
- **Real stage weights of the PNO chain.** The pump rows for PNO core 1 (`DM 0xC2F4A..`) live on the tone-chip side, ahead of the lane the FX strip receives; they are in the lane already (lane level matches the native bank to 0.15 dB, addendum 6). They are not a separate gain after the lane.

**Conclusion: negative.** Neither remaining candidate explains any of the 10.3 dB: unit stage 0 dB (gates closed by the firmware's own posts; 5.15 dB only as a forced probe), `0xC04C0` 0 dB (no producer). Routes eliminated for the Vox PNO1 residual: FX core 2 (loader lists), unit stage `0xC2882` (gated off), strip copy `0xC04C0` (empty), master gain (volume word at its cap), swell word (+4.15 dB, already counted). No native change, no flag, D292 untouched, no decision number.

## Implications

- The `+0x8C` slot weighs +5.9 dB for a unity copy (EMPIRICAL probe), but the loader lists show FX2 is not fed the organ lane (VERIFIED), so this is not the Vox residual's explanation. The residual stays unexplained by firmware.
- Unit stage and `0xC04C0` contribute 0 dB at the firmware's own weights (VERIFIED dump); no firmware path found adds the 10.3 dB.
- Row 25 stays open; FX core 2 is now excluded as the source by the loader lists.
- Addendum 13's verdict ("FX2 is not shown to be the explanation") stands only as "FX2's own stages were fed at the wrong summation point".

## Follow-ups

- Closed here: the gated unit stage and `0xC04C0` (section above). What is left is not firmware: the clip equivalent (recording gain, pedal position) or a hardware capture, which the owner rule excludes.
- The harness ping/pong lockstep of FX1 and FX2 is moot while FX2 has no organ input.

Reproduce (local images only):

```bash
NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 \
  NS4_LLE_CC=4:127:800 NS4_LLE_FX_DUP=0x68,0x8c \
  lle_golden --dir C:/tmp/voxrun --scenario pno-key --ticks 12000 --wav OUT
```
