# Amp drive and cabinet on the organ chip (PNO core 1)

- **Checked date:** 2026-12-22.
- **Sources (local, never committed):** OS v1.66 flat SRAM images of FX core 2 and PNO core 1 (`tools/ns4_dsp_images.py`, `tools/ns4_dsp_ldr.py --sram`), the ARM boot message scripts (`tools/arm_bulk_tables.py capture`), the amp type capture of `tools/fx_clients.py --slots amp.csv --slot Amp --units 3 --types-only`, the committed goldens `fx/tests_amp_golden.rs`, `fx/tests_cabinet_golden.rs` and taps `fx/fw_cabinet_taps.rs`.
- **Question:** the D158 compare could not install the Amp drive and cabinet in the live FX chain. Do the organ chip's own copies, which its boot installs, give the output the port was verified against?

## 1. Short answer

Yes. The PNO core 1 copies give the FX core 2 goldens word for word. The port therefore equals the organ lane as closely as it equals those goldens: drive 1.4e-6 (Twin) and 1.7e-4 (JC) of the output peak, drive plus cabinet 9.0e-4 ([fx-type-map](fx-type-map.md) s8, s10).

| Routine | FX core 2 | PNO core 1 | Code | Status |
|---|---|---|---|---|
| Drive, `0x14E` short words | `0x1228CF` | `0x1235AA` | 0 words differ | VERIFIED |
| Cabinet A | `0x122A1D` | `0x1236F8` | identical ([fx-type-map](fx-type-map.md) s10) | VERIFIED |

The PNO boot writes `0x1235AA` to the organ chain row `0xB0482` and `0x1236F8` to `0xB0483` (`pno_core1.script`, VERIFIED), after the tone stack row `0xB0481` ([organ-amp-copies](organ-amp-copies.md)).

## 2. Oracle run

`python tools/fx_amp_pno.py FX/core2_sram.bin PNO/core1_sram.bin amp.csv`: the PNO routines run in `sharc-fx` on the PNO image, after one pass of that chip to `0x1212E7` (the pass context of `tools/fx_leslie_run.py`, EMPIRICAL), with the context template of the image and the type words.

| Case | Compared with | Output words differing |
|---|---|---|
| Drive: Twin `kAmpDrive` 14, JC 100, Twin 127 | committed goldens | 0 of 192 each |
| Drive then cabinet, Twin 14, 768 frames | committed golden | 0 of 1,536 |
| Drive, all six types at `kAmpDrive` 64 | FX core 2 run live | 0 of 192 each |
| Cabinet impulse response, all three cabinets, 400 samples | committed taps | 0 of 400 each |

Control: the wrong type words, or `kAmpDrive` 15 for 14, change 190 of 192 words, so the compare does detect a difference.

Not done: a run of the whole organ pass with the chain rows installed (the routines are called directly after a pass).

## 3. Synth units install the other cabinet routine

The FX core 2 boot rows after each tone stack row are drive then cabinet:

| Units | Tone stack | Drive | Cabinet |
|---|---|---|---|
| 3 synth | `0x124497` | `0x1228CF` | **B, `0x122B1D`** |
| 2 piano | `0x1243F4` | `0x1228CF` | A, `0x122A1D` |
| organ (PNO core 1) | `0x1250CF` | `0x1235AA` | A, `0x1236F8` |

The install words are VERIFIED (boot script). The unit kind of each FX row follows from its tone stack row ([fx-eq-words](fx-eq-words.md) s8), by row order. The native engine runs routine A's response on synth layers: ASSUMED. Routine B is A's front end plus a mix of a second buffer before the biquad bank ([fx-type-map](fx-type-map.md) s10); what feeds that buffer in a synth unit is not traced.

**Update 2026-12-23:** traced and ported opt-in. The buffer is the same channel's input, delayed; routine B is not routine A's front end plus a mix, it has its own words and runs at `2F` ([fx-synth-cabinet](fx-synth-cabinet.md)).

## Implications

- The organ Amp drive and cabinet need no separate port: same code, same output in the oracle.
- The equality of the two drive copies in [fx-type-map](fx-type-map.md) s8 moves from ASSUMED to VERIFIED.
- Synth layers with an amp may not match the chip: the unit installs cabinet B. No default changes here.

## Follow-ups

1. Done 2026-12-23: cabinet B of the synth units ([fx-synth-cabinet](fx-synth-cabinet.md)).
2. A recording of an amp other than Twin (no clip has one).
