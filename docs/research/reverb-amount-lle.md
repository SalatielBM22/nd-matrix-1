# `kRvbAmt` dry and wet level: the LLE end to end

- Checked date: 2026-12-23
- Sources: `lle_golden` with the owner's own OS 1.66 images (git-ignored), factory program "B3 Old Forest", `crates/nord-core/src/fx/fw_map.rs`
- Question: bean `ns4-ubmo`. Do the LLE's dry and wet levels follow the `kRvbAmt` words, and what is left of the wet level calibration?

## Method

Note `pno-key` with the program reverb installed as Hall (type 8), at `kRvbAmt` 0, 38 and 127, 112,000 ticks, note held 0.58 to 2.9 s.

```bash
export NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 NS4_LLE_BOOT_POOLS=1 NS4_LLE_FX_INSTALL=2600,50
NS4_LLE_FX_EDIT="1BA=8,1BC=<amount x 65536>" lle_golden --dir <lle dir> --scenario pno-key --ticks 112000 --wav <out> --write --pins <pins>
```

The words were read with `NS4_LLE_DM_DUMP=fx2:0xc1a29:4`. Gains are least-squares fits of one render on the others.

## Findings

| Item | LLE | `kRvbAmt` words (`fw_map`) | Verdict |
|---|---|---|---|
| Send and dry words at 38 | `0.15010`, `0.98867` | `reverb_send` 0.15010, `reverb_dry` 0.98867 | equal |
| Dry gain at 38, first 100 ms of the note | 0.9837 | 0.9887 | 0.04 dB apart |
| Dry gain at 127, first 50 ms | 0.0000 | 0 | fully wet at maximum, as manual p.52 says |
| Held wet level, 38 against 127 | -12.1 dB | -16.5 dB (send ratio) | **not the send ratio** |
| T60 after release, 38 against 127 | 4.6 s against 8.8 s | same (a linear stage) | **not linear** |

The render at 38 is not `g x dry + k x wet(127)`: the fitted `k` falls from 0.30 (0.6 to 1.5 s) to 0.07 (3.5 to 4.5 s). Either the amount changes more than the send in the LLE's chain, or a stage in it is level dependent. Not traced. The port's multi-tap reverb is linear in the send.

## What cannot be settled here

- **Wet level against the hardware** needs a recording in which the reverb tail can be told apart from the instrument: a single source, a clean release, a known program. None is in the repository.
- The LLE numbers above depend on the tap words of its boot state, which are themselves open (`ns4-69p5`). The dry gain and the send and dry words do not.

## Implications

- No code change: the dry and send words in `fw_map` match what the LLE installs.
- The wet level stays uncalibrated against hardware.

## Follow-ups

- Find why the LLE's wet at 38 is not the send ratio under its wet at 127 (compare the words of every stage of the chain between the two runs).
- The bean's provenance tags concern the legacy FDN constants, used only under `--legacy-reverb`.
