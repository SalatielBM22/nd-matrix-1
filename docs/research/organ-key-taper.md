# B3 footage weights: the ARM key taper table

- **Checked:** 2026-12-22, ARM v1.66 and v1.68 `bank0_CODE`.
- **Sources:** `bank0_CODE` offset `0x2809DC` (v1.66), `0x280D44` (v1.68); captured key-down writes (`b3_keys::KEY_W`, [core-vs-lle-audio](core-vs-lle-audio.md) s8); `cargo test -p nord-core b3_key_taper`.
- **Question:** what are the key weights of 2 2/3' to 1' (`footage_column` ASSUMED the 4' column) and between the 24 captured keys?

## Findings

| Item | Result | Tag |
|---|---|---|
| Table | 128 keys x 9 footages (16' to 1'), one `u32` each, only the low byte non zero | VERIFIED |
| Reference | literal pointer at `0xC00227A8` (v1.66) | VERIFIED |
| Versions | identical in v1.66 and v1.68 | VERIFIED |
| Unit | `W = d7 * value * 2^-19`, `d7 = 127` at drawbar 8 | VERIFIED |
| Check, 16' to 4' | all 24 captured keys, difference below 2e-6 | VERIFIED |
| Check, 2 2/3' to 1' | LLE weights at keys 60, 72, 84 (four digits) | VERIFIED |
| Index | row = note number; keys below 37 and above 96 repeat the end rows | VERIFIED (table), EMPIRICAL (row = note outside 21..108) |

## Implications

- `footage_column` and `upper_footage_ratio` are approximations of this table. A per-footage ratio to the 4' column does not exist: the columns have different shapes.
- The table is firmware data, so it is read from the user's OS file (D128). Since D1158 it is on by default wherever `NS4_WAVE_TABLES` names a readable file (`--b3-key-weights off` or `--legacy-all` turns it off); without the file the render is unchanged.

## Follow-ups

- Percussion has its own table: [organ-percussion-key-weights](organ-percussion-key-weights.md) (opt-in `--b3-percussion-weights on`). Without it the partial takes the 4' column of the captured rows.
