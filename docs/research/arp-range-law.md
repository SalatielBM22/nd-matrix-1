# Arpeggiator RANGE law

- **Checked:** 2026-12-22
- **Sources (local, never committed):** ARM image `target/fw_unpacked/bank0_CODE.bin` + `bank0_SRAM.bin` (v1.66) in the Unicorn harness, factory program A:16 `Horizon Whl`. Committed numbers: [data/arp-range-span.csv](data/arp-range-span.csv).
- **Question:** which notes does the pool hold for each stored RANGE value (`Edt_Syn_kArpRange`, 0..127)? [arp-fw-vs-native](arp-fw-vs-native.md) s7 had brackets from 14 values.

## Method

`tools/arm_arp_range.py` patches layer C (RANGE, direction Down, Pattern off), holds a chromatic octave 60..71 and reads the highest note played. One process per raw value, about 100 s each.

```bash
C=target/fw_unpacked
python tools/arm_arp_range.py run $C/bank0_CODE.bin $C/bank0_SRAM.bin "Horizon Whl.ns4p" \
  --eeprom target/oled/eeprom.bin --raw 47 --out out/47.json
python tools/arm_arp_range.py collect out --csv docs/research/data/arp-range-span.csv
```

`--keys` replaces the held chord; `predicted_pool` is the law.

## Findings

| Finding | Evidence |
|---|---|
| The top note changes only at multiples of 8 | 128 rows of the CSV, no failed run. Each of these 0.5 s runs saw only the first notes of the walk (column `distinct_notes`) |
| Pool size for 12 held notes: 12, 13, 14, 15, 24, 25, 26, 27, 36, 37, 38, 39, then 48 from raw 96 | **Inferred** from the top note (`top - 59`; column `span_semitones`), not counted |
| `k = min(raw / 8, 12)`: `k / 4 + 1` octaves of the chord plus its lowest `k % 4` notes one octave higher | 18 further runs: 1 to 6 keys, chords wider than an octave; the set of notes played equals `predicted_pool` in all 18 |
| The interpolated `firmware_span` agrees on triads at the captured raws and over-counts larger chords between them | test `the_range_law_switch_changes_the_pool_of_a_large_chord` |

Limits: the 18 chord runs compare the set of notes, not their order; the walk order is that of D166. One program and layer. Not heard on hardware.

## Implications

- `--synth-arp-range-law` plays the ARM pool. Default unchanged.
- OQ71 (answered 2026-12-22): `k` gives 13 RANGE positions, four per octave, and each adds one chord note, not a fixed number of semitones. The manual's "1/3 octave" is one note of a triad. The count of hardware detents on the panel itself is not measured.
- A range edited on the panel now lands on these positions under the law (whole octaves exact; the engine's thirds map to the first and third quarter, ASSUMED). Before, "2 octaves" played one extra note.

## Follow-ups

- Owner: flip the default, then retire `firmware_span`.
- `arp_order.rs` models three RANGE steps per octave; the ARM has four.
- Saving a panel-set range with the law on: `invert_arp_modes` (`synth_params_arp.rs`) still writes `round(thirds * 127 / 9)`, so 2 octaves saves as raw 42 and reloads at position 5 (one extra note). Writing `8 k` alone does not work: the panel decode `range_thirds` reads raw 64..71 (3 octaves under the law) as 5 thirds, so the decode needs the law too.
