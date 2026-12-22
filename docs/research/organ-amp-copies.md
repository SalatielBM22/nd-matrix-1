# The organ unit's Amp EQ and LP24 / HP24 are the FX routines

- **Checked date:** 2026-12-22.
- **Sources:** OS v1.66 `target/fw_unpacked/bank0_CODE.bin` (local, never committed, D20/D128), `tools/organ_amp_copies.py`, [data/fx-param-fits.csv](data/fx-param-fits.csv), [data/org-system-load-pno1.script](data/org-system-load-pno1.script).
- **Question:** the organ FX units run on the PNO chip. Is their Amp EQ (and LP24 / HP24) the routine already ported from the FX chip, or something else to port?

## 1. Routines (VERIFIED, run of the tool)

| Routine | FX core 1 | FX core 2 | PNO core 1 (organ) | Parcels | Difference |
|---|---|---|---|---|---|
| Tone stack, 2 frames | `0x124D68` | `0x1243F4` | `0x1250CF` | `0xA3` | none |
| Tone stack, 4 frames | `0x124E0B` | `0x124497` | `0x125172` | `0xEF` | none |
| LP24 / HP24 pair | `0x124EFA` | `0x124586` | `0x125261` | `0x110` | two relocated pointers (the LP and HP output snippets) |

```bash
python tools/organ_amp_copies.py target/fw_unpacked/bank0_CODE.bin
```

- `0x125261` is the LP24 / HP24 pair, **not** the tone stack as [amp-types-789](amp-types-789.md) first said.
- `0x1250CF` is the "in-place stereo filter" of [organ-preamp-search](organ-preamp-search.md) s10.3: it is the 2 frame tone stack. Its linear -2.4 dB at boot state is the stack with boot words.

## 2. Which tone stack the organ installs (VERIFIED, committed boot log)

The PNO boot writes the pointer `0x1250CF` into the organ Amp chain row `0xB0479` (`org-system-load-pno1.script`, pc `0xC021D02C`); the second row set holds it too ([leslie-locate](leslie-locate.md)). No write of `0x125172` is in that log. So the organ runs the 2 frame routine, the one `FwToneStack2` ports.

## 3. Words (VERIFIED, committed capture)

For every `kAmpTreble`, `kAmpBass`, `kAmpMid` and `kAmpMidFreq` word, the organ unit writes the same value series as the piano unit (1,407 of 1,408 words; the other, organ type 9 bass -58, reads the integer 1, a capture artefact: types 0 to 8 match there). Its offsets differ by a constant: +18 in the Amp context, +2 in the filter list `0xC044398C` (checked by `tools/tests/test_organ_amp_words.py`).

## Implications

- `FirmwareFx::eq` already covers the organ: same routine, same words. It is on by default (`FirmwareFx::DEFAULT` is `ALL`), as is `FirmwareFx::lp24` for the LP24 / HP24 pair, so organ layers already run both. Nothing new to port, and this note moves no default. No hardware clip has scored the EQ.
- The roadmap's "organ unit EQ routines `0x124344` / `0x124270`" were not an EQ: they are `kFx1Type` RM and `kFx2Type` PHAS 1 (FX pcs `0x1239D0` / `0x1238FC`), both ported (`fx/fw_rm.rs`, `fx/fw_phas1.rs`). Their organ copies were not compared here.
- The organ output stage `0x1229B3` (Vox) is ported and on by default ([b3-vox-presence-status](b3-vox-presence-status.md)). The level constant `K` stays `EMPIRICAL` ([organ-output-law](organ-output-law.md)); it needs a hardware capture.

## Follow-ups

1. A hardware clip with a boosted organ mid or treble, to score `FirmwareFx::eq`.
