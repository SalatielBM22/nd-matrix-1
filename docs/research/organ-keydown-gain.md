# The B3 key-down gain, and `G` up to its ceiling

**Checked:** 2026-12-22
**Sources (local, never committed):** the OS v1.66 update file, `target/fw_unpacked/bank0_{CODE,SRAM}.bin`, the PNO core 1 image, the ARM boot log (`tools/arm_bulk_tables.py capture`), `sharc-chain` (oracle), the booted ARM harness with the real note-on path (`tools/arm_zone_capture.py`, a code hook on `0xC00BF890`).
**Question:** do the capture scripts call the key-down routine as the firmware does?

## 1. Answer

| Item | Result | Tag |
|---|---|---|
| Arguments on the real path, model 0 (B3) | A MIDI note-on calls `0xC00BF890(item, key, 256, 0)` for the drawbar item and `(item, key, 256, velocity)` for the percussion item. `r2` is a gain, 256 = unity | VERIFIED (run, code hook, key 60, velocity 100) |
| The capture scripts | Passed `(key, 100, 0)`: the velocity in the gain register. Every B3 weight, `G` step and voice amplitude was `100 / 256` of the firmware's | VERIFIED (run) |
| Corrected call against the real path | Key 60, drawbars `888800000`: the four window 1 words, the window 2 word and `G` are equal | VERIFIED (run) |
| Old against new tables | Every delta of `b3-fw-keys.csv` is 2.56 times the old one (window 1 and 2 to 0.3 %) | VERIFIED (run) |
| Percussion rows | Window 2 of the new table equals `b3_perc_fw::KEY_WEIGHT_BITS` for keys 24..102 (that table was captured on the real path) | VERIFIED (compare) |
| Native weights (`b3_keys::KEY_W`, the default path) | Already the gain-256 words; no default changes | VERIFIED (run, key 60) |

## 2. What was regenerated

All by the commands in [b3-stage-fw](b3-stage-fw.md) and [b3-processor-fw](b3-processor-fw.md), with `tools/organ_b3_pass.keydown_args` supplying the arguments.

| File | Change |
|---|---|
| [b3-fw-keys.csv](data/b3-fw-keys.csv) | 1,301 rows, the same keys and words, values x 2.56 |
| [b3-voice-slots.csv](data/b3-voice-slots.csv) | 85 keys; words 4, 5, 14, 15 (amplitudes) and word 23 change |
| [b3-fw-chord-delta.csv](data/b3-fw-chord-delta.csv) | the same 131 addresses; windows, `G` and voice amplitudes change |
| [b3-fw-chord-golden.csv](data/b3-fw-chord-golden.csv) | 48 oracle calls of the new chord |
| [b3-stage-lines.csv](data/b3-stage-lines.csv) | 7 cases, 49 oracle lines, about 2.5 times the old ones |

The stage still matches every oracle line within 0.1 dB, the chord windows word for word and the 48 golden calls bit for bit.

## 3. `G = phi(S)` above 2.25

`S` is the plain sum of the per-key, per-drawbar steps. With the corrected tables the run of keys 24..108 at `888888888` reaches `S = 5.45` (the old tables ended at 2.13), and `DM 0xB44C9` shows:

| `S` from | `G` there | Slope |
|---|---|---|
| 0 | 0 | 1 |
| 0.5 | 0.5 | 1/2 |
| 1.0 | 0.75 | 1/4 |
| 1.5 | 0.875 | 1/8 |
| 2.25 | 0.96875 | 1/32 |
| 2.75 | 0.984375 | 1/64 |
| 3.5 | 0.99609375 | 1/128 |
| 3.75 | 0.998046875 (511/512) | 0 |

VERIFIED (all 85 words of the run against the sum of the nine one-drawbar runs; test `g_follows_the_arm_run_up_to_its_ceiling`). The older rule "the slope stops halving at 1/8" ([organ-bass-key-tables](organ-bass-key-tables.md) s3) agrees with this table up to `S = 2.25`, which is all it had data for.

## 4. `STAGE_FIT`

D291 multiplied the stage by 1.76 because it played 1.76 times under the tail path. With the corrected tables and no fitted gain, single keys sit within 0.8 dB of the tail path (16' and 8' of key 60, 8' of keys 36 and 84; test `the_layer_stage_sits_at_the_tail_level_within_one_db`). `STAGE_FIT` is removed. The `organ_b3` clip scores of D291 were measured with the old tables and gain and were **not re-run** (the recording is not in this session).

## 5. Not covered

| Item | State |
|---|---|
| B3 Bass (model 5) | The real note-on path does **not** call record 0's drawbar and percussion items, which the Bass captures drive. It calls two other items from the method at `0xC00BACE8`, with `(key, 256, 0)`, and they write different words (key 60: `DM 0x951FD = 0.0110` against 0.0322, with the levels still at their boot value, section 7). So the Bass tables are not corrected here: changing the gain alone would not make them the real ones. Their levels come from an update routine of their own (section 7) |
| Vox, Farfisa | A note-on does not call `0xC00BF890` at all |
| `organ-keydown-weights.md` and other earlier notes | Numbers read from gain-100 runs of model 0 are `100 / 256` of the firmware's |

## 6. The Bass items on the real path (checked 2026-12-22)

```bash
uv run --with unicorn --with capstone python tools/arm_bass_real_path.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin keydown.snap
```

One note-on of key 36, after a registration was written into one of the four organ records and its record update run.

| Run | Model 0 (B3) | Model 5 (B3 Bass) | Tag |
|---|---|---|---|
| Items the note-on calls | 1 (drawbars) | 2 | VERIFIED (run) |
| Drawbars of record 0 (`000000000`, `800000000`, `080000000`) | 3 or 4 weight words change | **none changes** | VERIFIED (run) |
| Drawbars of records 1, 2, 3 | none | none | VERIFIED (run) |
| Item high key `+0x10 = 0` (key 36 is above it) | the item's 12 words go | item 0: `0x95122`, `0x951FD`, `0x95209` and `G`; item 1: 12 words of both windows and the generator weights | VERIFIED (run) |
| Item high key `+0x10 = 62` | no word changes | no word changes | VERIFIED (run, listing `0xC00BF890`: `+0x0C` and `+0x10` bound the key) |

So the real Bass note-on does not read the organ records that the Bass captures and the opt-in Bass stage drive (the stage takes all nine layer drawbars through record 0's items; the manual gives B3 Bass only the 16' and 8' bass drawbars). Model 0 is the control: its record 0 drawbars do reach the note. An earlier text of this table called `+0x10` a level word; it is the item's high key. The levels are in section 7.

## 7. Where the two Bass items take their levels (checked 2026-12-22)

```bash
uv run --with unicorn --with capstone python tools/arm_bass_drawbars.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin keydown.snap
```

| Fact | Result | Tag |
|---|---|---|
| Owner of the two items | The object the note method `0xC00BACE8` runs on, items at `+0x28` and `+0x2C`. It is not one of the four organ records | VERIFIED (run) |
| Level of an item | Array at item `+0x18`, one integer per entry, count at `+0x14`: 2 entries in the first item, 6 in the second. The key-down multiplies by it | VERIFIED (run, listing) |
| Who writes the arrays | `0xC00BDC2C(object)`. The object stores it at `+0x3C` beside itself at `+0x38`, the pair each organ record uses for its record update `0xC00BE348` | VERIFIED (run, listing) |
| Why every earlier run missed it | The harness does not call it (its dirty and busy bytes `+0x50` / `+0x51` stay set, the arrays stay at the 64 they boot with). The capture scripts call the record update by hand for the same reason and never called this one | VERIFIED (run) |
| Input of the update | Three drawbar positions 0..8 at object `+0x40`, `+0x44`, `+0x48` | VERIFIED (listing, run) |
| Which edit writes them | `Edt_Org_Preset_kDb1` (`0x16D`) writes `+0x40`; `kDb2` (`0x16E`) writes `+0x44` and `+0x48`; `0x16B`, `0x16C` and `0x16F..0x179` write none of them | VERIFIED (run, values in Q16.16) |

`Db1` and `Db2` are the two bass drawbars (16' and 8') of the manual. Over all 81 pairs every level is exactly a part from 16' plus a part from 8':

| Item, entry | Follows | Level at 8/8 | Weight word it drives (key 36) |
|---|---|---|---|
| 0, 0 | 16' | 69 | `DM 0x951FD` (and `G`) |
| 0, 1 | 16' | 88 | `DM 0x95209` (and `G`) |
| 1, 0 | 16' and 8' | 139 (44 + 95) | `DM 0x9524D` |
| 1, 1 | 16' and 8' | 111 (35 + 76) | `DM 0x95259` |
| 1, 2 | 8' | 139 | `DM 0x95260` |
| 1, 3 | 8' | 106 | `DM 0x95265` |
| 1, 4 | 8' | 67 | `DM 0x95269` |
| 1, 5 | 8' | 44 | `DM 0x9526C` |

So one Bass key sounds two words of the first weight window and six of the second, not the nine drawbar words the opt-in stage writes.

## Reproduction

The nine one-drawbar runs and the merge:

```bash
for d in 800000000 080000000 008000000 000800000 000080000 000008000 000000800 000000080 000000008; do uv run --with unicorn --with capstone --with numpy python tools/organ_bass_state.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin b3-state-$d.csv --model 0 --drawbars $d; done
```

```bash
python tools/organ_b3_fw_keys.py build docs/research/data/b3-fw-keys.csv b3-state-*.csv
```

## Implications

- `--b3-processor on` now plays the firmware's level with no fitted gain. Defaults and `render_hash` are unchanged.
- The percussion item's weights and the drawbar weights of the stage are now on the same scale.

## Follow-ups

1. Recapture the Bass tables through the real path: install model 5, set the two positions, run `0xC00BDC2C`, then call the two items of the Bass object with `(key, 256, 0)` (section 7). Then point the opt-in stage at those eight entries.
2. Re-run the `organ_b3` clip with `--b3-processor on` where the recording is available.
