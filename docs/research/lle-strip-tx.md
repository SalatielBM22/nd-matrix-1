# LLE strip transmit and the level gap (round 45)

Checked: 2026-12-05.

Sources: `lle_golden --dir C:/tmp/lledir5` (B3 Old Forest) and `--dir C:/tmp/voxrun` (Vox), scenario `pno-key`, 12,000 ticks, `--wav`; native renders `pno-key_core_all.wav` (B3) and `pno-key_core_ts_vox.wav` (Vox) from `core_vs_lle`; [lle-core-alias](lle-core-alias.md); [lle-fx-stage-install](lle-fx-stage-install.md) rounds 19 to 28. Dumps and WAVs are local scratch (D20, D128).

Question: with the verified route, what do the host level and spectrum look like against the native render, and do the installed chain stages (amp types) change them?

## Method

`NS4_LLE_CORE_ALIAS=pno1:pno2` plus the new `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2` (`strip_tx.rs`): 80 words of `DM 0xC0000` of PNO core 2 go to receive block 2 of FX core 1 (`0xC01BC + 2 * 0x28`, strip `+0x50`; word 24 is `+0x68`) after every ARM tick. Identical to the `NS4_LLE_DM_COPY` aid of round 44 (same peaks), now a model option. Default off.

## Results

Levels in dBFS (peak / RMS), band energy in dB of the total (0 to 500 / 500 to 1 k / 1 to 2 k / 2 to 4 k / 4 to 8 k / 8 to 16 kHz):

| Run | B3 level | B3 bands | Vox level | Vox bands |
|---|---|---|---|---|
| native | -7.5 / -19.5 | -0.5, -13.4, -15.1, -14.1, -27.6, -50.9 | -6.1 / -20.2 | -1.4, -12.8, -7.5, -14.3, -27.8, -51.4 |
| harness lane only (default, Vox silent) | -36.5 / n.a. | n.a. | silent | n.a. |
| + strip TX (block 2) | -29.3 / -37.3 | -0.1, -24.5, -19.5, -50.5, -58.3, -43.3 | -38.8 / -51.2 | -1.1, -8.2, -12.2, -20.6, -31.8, -32.3 |
| + `NS4_LLE_FX_INSTALL=1000,25` | -23.8 / -32.9 | -0.1, -31.1, -18.3, -44.4, -57.0, -43.5 | -33.0 / -47.8 | -0.7, -17.3, -17.0, -10.4, -18.2, -29.7 |
| + `NS4_LLE_FX_AMP=1,1` or `3,3` | equal to the line above (same hash) | | equal (same hash) | |

EMPIRICAL (one boot per program, deterministic). The TX route lifts Vox from silent to -38.8 dBFS; the stage install adds +5.5 dB (B3) and +5.8 dB (Vox); the amp types change nothing, as in round 22. The gap to native stays at about 16 dB (B3) and 27 dB (Vox) peak.

## Implications

- The route is not the remaining gap: the words arrive, the stages that should shape them do not act. The pump leaves the stage weights at the strip default (round 23); the amp types do not reach the audio.
- The 8 to 16 kHz energy of the Vox run is high against native (-30 against -51 dB) while the mid bands are low: the frames-2-and-3 zero stuffing of the dry input (round 42) is still there because only two of four frames per pass are transmitted by core 1.

## Follow-ups

- Per-pass instead of per-tick transmit; the other two receive blocks (ORG core 1 sources).
- Find the strip words (`DM 0xC01BC..0xC02BF`) the ARM writes for a layer with amp and spring, and send them through the real message path; the pump skip of flagged stage tasks (rounds 19 to 28) is the lead.
