# Organ percussion path on the real firmware

Checked: 2026-12-05.

Sources: OS v1.66 ARM image run in the emulator (local-only `target/fw_unpacked/`, derived values only, D20/D128); `tools/arm_organ_perc.py` (new), `tools/arm_edit_capture.py`, `tools/arm_zone_capture.py`; [keydown-zones](keydown-zones.md), [organ-weights](organ-weights.md) s7, [arm-organ-messages](arm-organ-messages.md) s10, [organ-farfisa-bass](organ-farfisa-bass.md) s11; data [organ-percussion-keys-compact.csv](data/organ-percussion-keys-compact.csv).

Question: what does the ARM second engine family (`0xC00BF890` key-down, `0xC00BE348` record update, `0xC00BF610` key-up) send to the organ DSP for the B3 percussion, and where do the key-up and the velocity come from? (OQ19 tail, ROADMAP "Percussion path".)

Method: the zone-enabled rig of `arm_zone_capture` (organ layer A only, model 0 B3), the four percussion edit ids dispatched through the real layer client (`0x16B` enable, `0x177` harmonic, `0x178` speed, `0x179` level; value cells as `arm_edit_capture.apply_value`), then note-on velocity 100 and note-off, 8 ticks each (messages land at tick 3). Settings swept: off, on, +3rd, +fast, +soft, all. Keys 21..108 for off and on.

## 1. Findings

| Item | Result | Tag |
|---|---|---|
| Percussion item of a key-down | With enable on, the key-down sends a 5th voice record (`DM 0x954FA..0x95503`, `0x955A0/1`, `0xB4252..0xB4257`) and one **key weight** into window 2, `DM 0x95241 + (n - 24)` (keys 24..102, 79 words; `0x3CBE8000` at key 24 up to about `0x3D3F....`; table in `organ/b3_perc_fw.rs`). Keys 21..23 and 103..108 write no word in the window | VERIFIED (run, 88 keys, test `table_matches_the_derived_csv`) |
| Second harmonic partial | Ring word `DM 0xB3300 + fold(n - 24)` (fold by 12 into 0..78: key 21 to 9, 103 to 67) holds the percussion partial index `0xB3300 + i`, as the drawbar items hold theirs | VERIFIED (run, 88 keys) |
| Key carrier | `DM 0xB44CB = 2 x key weight` (clamped to the end keys 24 and 102), 0 on key-up | VERIFIED (run, 88 of 88) |
| Drawbar weights while percussion is on | The words of the wheels shared with the percussion item step down by the generator rule `T[note][n]` of [organ-farfisa-bass](organ-farfisa-bass.md) s11 (note 60: `0x3EBDA560` to `0x3E96C750`, 0.794; `0x3EE674E0` to `0x3EB4D890`, 0.785); it is the "n-th write" rule, not a fixed dip, so the native `0.708` Normal dip stays unsupported by this capture | VERIFIED (run) / reading EMPIRICAL |
| Key-up | `0xC00BF610` sends the same words back to rest: weight word 0, `0xB44CB = 0`, voice-record gains to `0x7F00`/`0x10`..., `DM 0xB44C2 = 0x34000000`; no decay value is sent, the percussion tail is DSP side | VERIFIED (run) |
| Velocity | None: the key messages of velocity 1..127 are identical (already [keydown-zones](keydown-zones.md) s4); percussion adds no velocity word | VERIFIED (run, 3 notes with percussion on) |
| Speed edit (Fast) | `DM 0xB44B8` `0x3F7FFF58` to `0x3F7FFC10`, `0xB44BC` `0xB7C00000` to `0xB8668000`, and `0xB44BE` x 1.4500 exactly. `1 - 0xB44B8` is 1.0e-5 (slow) and 6.0e-5 (fast): **6.00 x** | VERIFIED (run); reading as decay pole ASSUMED |
| Level edit (Soft) | `DM 0xB44BE` x **0.230537** (-12.75 dB), `DM 0xB44EB` 0 to 1.0 | VERIFIED (run); roles ASSUMED |
| Enable | `DM 0xB44C0` 1.0 (off) to 0.7 (`0x3F333332`, on), `0xB44BE` = `0x3EB23278` (0.348) for slow normal, plus the key-down percussion item above | VERIFIED (run) |
| Harmonic (2nd / 3rd) | The edit stores one flag (`0x901EE3F4`, the only RAM word that differs from harmonic 0, 4 MB diff) in the percussion state object; it is read by the record update `0xC00BE348` at `0xC00BE520`, which runs periodically: with a key held, the 2nd harmonic item written at tick 3 is replaced at **tick 233** by the 3rd (`DM 0x95265 = 0`, new item `0x9526C`, `0xB44CB` re-sent). That is why an 8 tick capture saw no difference. After the update has landed (300 ticks) the key-down writes the 3rd harmonic directly: weight `DM 0x95241 + (n - 24) + 7` (a semitone offset +7 = 19 - 12, the 2 2/3' partial over the 4'), keys 21..95 (75 words), ring partial `0xB3300 + fold(n - 24 + 7)`, `0xB44CB = 2 x weight` (keys 96..108 have a carrier but no window word). Table `organ/b3_perc_fw.rs`, [organ-percussion-keys-3rd.csv](data/organ-percussion-keys-3rd.csv) | VERIFIED (run, 88 keys, test `third_table_matches_the_derived_csv`) |

## 2. Comparison with the native model

| Parameter | Native (`organ/mod.rs`, `drawbar_sum.rs`) | Firmware ratio | Verdict |
|---|---|---|---|
| Fast / slow decay | `tau` 0.18 s / 0.55 s (ratio 3.06) | pole step ratio 6.00 | differ if `0xB44B8` is a per-sample pole; open |
| Soft vs normal level | gain 0.06 / 0.12 (-6.0 dB) | -12.75 dB | differ if `0xB44BE` is the level; open |
| Fast vs slow level | same 0.12 | +3.2 dB (x 1.45) | differ; native has no fast boost |
| Per-key level | flat | table of 79 weights (about +4.6 dB from key 24 to key 60, then falling) | not modelled |

None of the native constants is changed here: the signal path from the words to the audible partial is the B3 processor `0x121E2B` (D-open, [b3-tone-source](b3-tone-source.md)), so the meaning of `0xB44B8..0xB44BE` is not yet confirmed by an oracle render.

## Implications

- The percussion is a regular key item of the same generator as the nine drawbars, with a per-key weight table (now committed as VERIFIED data, `organ/b3_perc_fw.rs`, not wired) and global coefficients that depend only on speed and level.
- Key-up and velocity: no velocity source exists for the organ; key-up is a plain reset of the same words.

## Follow-ups

1. Not done in this pass (an oracle render of the B3 processor `0x121E2B` with the percussion block needs the Python SHARC replay of `tools/organ_b3_pass.py` with new key sets and a hardware percussion clip; none exists): render the B3 processor with the percussion block of `perc_block()` against the oracle to confirm the roles of `0xB44B8..0xB44BE` and to fit the decay time; then add an opt-in `--b3-percussion-fw` flag (default flip needs the owner).
2. Done (2026-12-05): the 3rd-harmonic path, see the Harmonic row. Open: the record update period (230 ticks at 1 tick = 1 ms ASSUMED) and what the update does to a speed / level edit (not re-captured after settling).
3. Fold of the keys 103..108 (no window word) and a second drawbar setting (the table is for the default program).
