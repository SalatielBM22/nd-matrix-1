# Vox and Farfisa vibrato types in a program

**Checked:** 2026-12-22
**Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin` (OS v1.66), the factory backup (RevK v1.66), `tools/arm_vibrato_types.py`.
**Question:** where does a program store the Vox vibrato type that the firmware feeds to the Vox depth word, and what else do the remaining organ `ASSUMED` tags need?

## 1. Recall

The three fields of `Vintage Vox J3` were patched, the program recalled by the firmware, and the edit values read from the organ layer stores.

| Patched (B3, Vox, Farfisa) | Held in `0x168`, `0x169`, `0x16A` | Status |
|---|---|---|
| 4, 0, 3 | 4, 0, 3 | VERIFIED (run) |
| 1, 1, 0 | 1, 1, 0 | VERIFIED (run) |
| 0, 2, 2 | 0, 2, 2 | VERIFIED (run) |

Organ block bits (payload offset 45): 130..132 B3, 133..134 Vox, 135..136 Farfisa.

```bash
python tools/arm_vibrato_types.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \
    --eeprom target/oled/eeprom.bin "Vintage Vox J3.ns4p" --types 4,0,3
```

## 2. Factory bank

384 programs: no enabled layer with the Vox model has vibrato on (`Vox Like Me` and `Vox Rising Sun`, Bank C, have it on a disabled layer A). The default triple is (C3, V3, 3), for which the B3-type rule and the Vox type give the same Vox depth.

## 3. Other organ tags

| Item | Result | Status |
|---|---|---|
| Organ velocity | the MIDI key path sends identical B3, Vox and Pipe1 words at velocity 1, 32, 64, 100, 127 ([keydown-zones](keydown-zones.md) section 4); only the direct handler of [organ-weights](organ-weights.md) scales by it | VERIFIED (earlier run), comment corrected |
| Vox drawbar to level slot | already decoded and implemented ([organ-vox-start-state](organ-vox-start-state.md) section 4) | VERIFIED (listing), comment corrected |
| Drawbar curve reaching the DSP | Pipe1 / Pipe2 bank sender: words linear in the curve ([organ-weights](organ-weights.md)). No sender found for the other models | VERIFIED for Pipe, ASSUMED otherwise |
| Organ model value order | string pool `0xC02C75F4` lists the names ([organ-model-paths](organ-model-paths.md)); that the value order matches the UI order is not checked | EMPIRICAL |

## Implications

- A Vox program with vibrato on took its depth from the B3 setting. `--vox-vibrato-program on` uses the stored Vox type; the default is unchanged (D1089).

## Follow-ups

1. Flip the default after the owner accepts it.
2. The order of the four Farfisa types and their depth words.
