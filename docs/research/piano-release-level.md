# Piano key-up sample: which record plays and how loud

- **Checked:** 2026-12-22, OS v1.66, ARM harness, factory bank v1.66.
- **Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin`, `.reference/` factory bank. Before: [piano-release-voice](piano-release-voice.md) (4 velocities of one sound).
- **Question:** what level does the key-up sample have between the sampled velocities, and does it depend on the sound?

## 1. Result

It depends on both. The assumed ramp (1.0 up to velocity 100, linear to 0.922 at 127) was wrong: the level is a step function of the strike velocity, different per sound and note.

| `F15` of note 60 by strike velocity | v100 | v105 | v110 | v116 | v117 | v127 |
|---|---|---|---|---|---|---|
| Velvet Grand Med | 1.0 | 1.0 | 1.0 | 1.0 | 0.922 | 0.922 |
| Astoria Grand Lrg | 1.0 | 1.0 | 0.933 | 0.933 | 0.933 | 0.933 |
| Black Upright Med | 0.841 | 0.749 | 0.749 | 0.683 | 0.683 | 0.683 |
| Wurlitzer 1, Felt Upright Lrg | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 | 1.0 |

Note-off velocities 1 and 127 give identical words.

## 2. Law (VERIFIED)

1. `p` = stroke record byte `0x33` of the note's own layer-0 stroke, chosen at note-on.
2. Start at `q = p`. Take the layer-2 (key-up) record with the largest threshold (byte `0x74`) at or below `q`. While `p` is above that record's byte `0x05`, add 5 to `q` (up to 249) and pick again (selector `0xC00A22B0`, loop at `0xC00A2654`).
3. `F15 = level_q23(max(0, rec[0x5E] + 2 X - 2 b))` (routine `0xC00A1E00`), `b` = signed byte at file offset `0x2B8 + note`, `X = 5`.

Check: 70 of 70 measured words on the five sounds above (note 60; Velvet Grand at 27 velocities from 101 to 127 and 7 from 1 to 99). `npno_level::key_up::tests::factory_sounds_reproduce_the_arm_key_up_words` repeats 8 of them from the bank.

ASSUMED: `X` is 5 in every run, but what writes it is not traced. The selector also has a position offset from record byte `0x5A` that stayed zero in every run and is not ported.

## Reproduce

```bash
uv run --with unicorn python tools/arm_piano_keyup.py target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --cache target/keydown.snap --ns4b ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --npno "Piano/Grand/Velvet Grand Med 6.1.npno" --scenario plain --velocity 117
```

## Implications

- `--piano-keyup-fw` and `--piano-slew-fw` now play the firmware's key-up stroke at the firmware's level (D1107). The default render does not use either.

## Follow-ups

1. A hardware clip of a single key-off (the open lead of piano-release-voice s3).
2. Trace `X` and byte `0x5A`; other notes than 60.
3. The pedal-down key-up placement is still unmodelled.
