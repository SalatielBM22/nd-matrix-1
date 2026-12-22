# B3 percussion key weights: the ARM table

- **Checked:** 2026-12-22, ARM v1.66 and v1.68 `bank0_CODE`.
- **Sources:** `bank0_CODE` offset `0x27BC7C` (v1.66), `0x27BFE4` (v1.68); the ARM key-down run in the emulator (`tools/arm_zone_capture.py` rig with `tools/arm_organ_perc.apply_perc`, v1.66); captured weights in `organ/b3_perc_fw.rs` ([organ-percussion-path](organ-percussion-path.md)); `cargo test -p nord-core b3_perc_weights`.
- **Question:** the percussion partial takes the 4' weight of the drawbar rows. Which weight does the firmware use, and where does it come from?

## Which weight

| Evidence | Says |
|---|---|
| [organ-percussion-path](organ-percussion-path.md) (D284) | the key-down writes a separate percussion word `DM 0x95241 + (n - 24) [+ 7]` |
| [organ-percussion-oracle](organ-percussion-oracle.md) (D289) | the word is silent in the processor. **Superseded:** the envelope was never charged in those runs |
| [organ-percussion-consumer](organ-percussion-consumer.md) (D465) | `0x121E2B` reads it; zeroing it silences the partial |
| [core-vs-lle-audio](core-vs-lle-audio.md) s9 | the LLE lane has no percussion partial: its program recall leaves the level `0xB44BE = 0`, so it says nothing about the weight |

The evidence decides it: the partial takes the percussion word, not the 4' drawbar word. VERIFIED (D465).

## Source of the word

| Item | Result | Tag |
|---|---|---|
| Path | the percussion record of each key object holds a row `[2nd, 3rd]`; the key-down forms `((row[harmonic] * 256) >> 4) * 127` and accumulates it per window word | VERIFIED (run, v1.66, keys 24, 25, 37, 60, 61, 84, 102) |
| Table | 128 keys x 2 harmonics, one `u32` each, only the low byte non zero | VERIFIED |
| Unit | `W = 127 * value * 2^-19` | VERIFIED |
| Check | all 79 captured 2nd and 75 captured 3rd harmonic weights, bit exact, v1.66 and v1.68 | VERIFIED |
| Window | a word is written only for `0 <= n - 24 [+ 7] <= 78` (keys 24..102 2nd, 21..95 3rd, of 21..108) | VERIFIED (run, D284) |
| Window below key 21 and above 108 | same rule | ASSUMED |

The runtime copy of the row (RAM) was located in the emulator; the image block was then found by searching for the captured values. No literal pointer to it was found, so the link from image block to RAM row rests on the value match (154 of 154).

## Against the default

Partial level with the option on, relative to the 4' column used by default (derived from the two tables):

| Harmonic | Keys 36..96 | Mean | Key 60 |
|---|---|---|---|
| 2nd | +0.5 to +4.0 dB | +1.8 dB | +1.7 dB |
| 3rd (keys 36..88) | -2.5 to +9.3 dB | +2.8 dB | +1.1 dB |

## Implications

- `--b3-percussion-weights on` reads the table from the user's OS file (D128). Default off; the default render is byte identical (`render_hash`).
- Superseded: the processor treats the percussion window differently from a drawbar window; the option now follows it, with no 0.12 anchor ([organ-percussion-response](organ-percussion-response.md)).
- With the option on, keys outside the window have no percussion (2nd: below 24 and above 102; 3rd: below 17 and above 95).

## Follow-ups

- No hardware clip with percussion exists, so the option is not scored against the instrument.
- The committed captured tables in `organ/b3_perc_fw.rs` are firmware values; they could be replaced by this runtime table.
