# Multi-tap reverb: which circular-buffer rule its fingerprints use

- **Checked:** 2026-12-22.
- **Sources:** `tools/fx_rvbmulti.py golden`, `sharc-fx`, `git bisect`, the FX core 2 SRAM image of v1.66 (local); [D1110](../decisions/D1110-sharc-plus-circular-buffer-bounds-are-signed-compares.md), [sharc-fx-sim-diff](sharc-fx-sim-diff.md).
- **Question:** why did `sharc-fx` return a silent multi-tap reverb (types 2..11), and which rule do the committed fingerprints follow?

## Cause

`git bisect` over `crates/nord-sharc` ends at `6439abad3` (PR 1160, the 214xx circular-buffer rule). `sharc-fx` never sets `Core::sharc_plus`, so it ran this SHARC+ image with the 214xx rule. The later `MODE1` / `MODE2` / `PCSTK` change (PR 1221) is not the cause: it merged after the break.

## The three rules

The tap lists step `I2` by words such as `0xC0000C56` with `CBUFEN` set (`B = 0x08020000`, `L = 0x5000`).

| Rule | Step `0x08022906 + 0xC0000C56` | Impulse of types 2..11 | Committed CSVs |
|---|---|---|---|
| 214xx (`sharc-fx` on `main` before this note) | `0xFFFFFFFF`: the sum stays below zero (D1160) | silent | no row matches |
| SHARC+ signed (D1110, ADSP-21571 simulator) | `0xC802855C` | sounds | no row matches |
| unsigned 32-bit (the model before D1110) | `0xC802355C` | sounds | all 40 rows match |

Turning each other SHARC+ rule of the model off, one at a time, changed nothing for type 2: only the bounds rule matters here.

`sharc-fx --cb-unsigned32` selects the third rule. `fx_rvbmulti.py` and `fx_rvbmulti_check.py` pass it, so the oracle reproduces the pins again. The default of `sharc-fx` and of `Core` does not change.

## How much the SHARC+ rule would change the reverb

`sharc-fx` with `sharc_plus` against the same binary with unsigned bounds, 12,000 calls per case:

| Input | Level of the difference against the unsigned-rule output (RMS) |
|---|---|
| impulse, amount 127 | -5.0 to -5.4 dB |
| noise, amount 63 | -12.5 to -18.0 dB |

The overall level moves by less than 1 dB; the taps differ. This is audible.

## Implications

- The index arithmetic of the native multi-tap reverb is not the one the ADSP-21571 simulator shows. Its parity claim holds against the unsigned rule only.
- What the chip reads through a flagged address is still not decidable on the simulator (the load stalls it; bean `ns4-xawx`), and the model reads zero there. So the signed rule alone does not prove what the hardware sounds like.

## Follow-ups

- Owner decision: port the signed rule to the native reverb (changes default audio, D22) or keep the pins until a hardware capture or silicon test settles the flagged loads.
- The two-type reverb (`fx_rvb*` tools, types 0 and 1) was not re-run under each rule.
