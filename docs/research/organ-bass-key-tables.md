# B3 Bass key tables per drawbar and percussion harmonic, and the `G` law above 0.9375

**Checked:** 2026-12-22
**Sources (local, never committed):** the OS v1.66 update file, `target/fw_unpacked/bank0_{CODE,SRAM}.bin`; the real ARM key-down through `tools/organ_bass_state.py`, `tools/organ_bass_voice.py`, `tools/organ_bass_gen.py` (all with the new `--harmonic` flag). Tracked derived data (class D, our captures): [bass-fw-keys.csv](data/bass-fw-keys.csv), [bass-voice-perc3.csv](data/bass-voice-perc3.csv), [bass-mix-golden.csv](data/bass-mix-golden.csv), [bass-state.csv](data/bass-state.csv) (six rows corrected).
**Question:** which drawbar and percussion settings change what the ARM writes on a B3 Bass key-down, and does the stage's `G` law hold over the whole keyboard?

Before this change the harmonic-0 captures reproduce the tracked `bass-state.csv`, `bass-voice-slots.csv` and `bass-gen-weights.csv` byte for byte.

## 1. Drawbars

| Finding | Result | Tag |
|---|---|---|
| Window 1 | linear per footage: nine one-drawbar runs at level 8, each scaled by the firmware law `[0,3,6,13,22,39,62,87,127]/127` and summed, equal the ARM run of the mixed settings `753000642`, `888000000`, `400000000` over 85 keys (426 words, max difference 0) and the full `888888888` run | VERIFIED (run; `a_mixed_registration_equals_the_arm_run` for keys 60 64 67) |
| Step of `S` | same law, difference at most 2.4e-7 (keys 24..102) | VERIFIED (run) |
| Window 2 | does not depend on the drawbars (nine runs equal) | VERIFIED (run) |
| Voice records | **depend** on which drawbar groups are non zero: `888888888` writes 501 voice words for keys 24..28, `888000000` 201, `400000000` 101, `000000000` 51. The stage keeps the `888000000` records | VERIFIED (counts), rule OPEN |

## 2. Percussion

Edits `0x16B` (on), `0x177` (harmonic), `0x178` (speed), `0x179` (level) before the key-down of keys 36, 60, 64:

| Edit | Key-down words | Tag |
|---|---|---|
| on, speed, level | unchanged | VERIFIED (run) |
| harmonic = 3rd | window 2 row moves from `n - 24` to `n - 24 + 7` with another weight; the carrier `0xB44CB` changes; voice record words 15 and 17 change (`bass-voice-perc3.csv`, 169 words); window 1, `S` steps and generator weights unchanged (85 keys) | VERIFIED (run) |

The harmonic word is written also with percussion off, so the stage follows the layer's harmonic whether or not percussion is on. `0xB44CB` is not written by the stage (processor use unproven).

## 3. `G` above 0.9375

**Superseded in part (2026-12-22):** the runs below passed the velocity as the key-down gain, so they only reached `S = 2.13`. Above `S = 2.25` the slope does keep falling ([organ-keydown-gain](organ-keydown-gain.md) s3). The statements below hold up to `S = 2.25`.

`G = phi(S)` with slope `2^-n` on `S` in `[n/2, (n+1)/2)` **stops halving at `n = 3`**. The ascending run of keys 24..108 at `888888888` ends at `G = 0.953440` (B3 model 0 and Bass alike). The per-footage steps give `S = 2.127519`: the old unbounded law reads 0.945470 (error 0.0080), the capped law agrees to 3.6e-7 after every key. The steps of keys 103..108 in `bass-state.csv` had been derived with the old inverse and were about 1.4 to 2 times too large; they are regenerated. The same `phi` serves the B3 stage (`--b3-processor on`). Above `S = 2.13` no key set exists; `phi` is clamped at 1 (ASSUMED).

## 4. Reproduction

```bash
for h in 0 1; do uv run --with unicorn --with capstone --with numpy python tools/organ_bass_state.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin state-h$h.csv --harmonic $h; done
```

```bash
for d in 800000000 080000000 008000000 000800000 000080000 000008000 000000800 000000080 000000008; do uv run --with unicorn --with capstone --with numpy python tools/organ_bass_state.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin bass-state-$d.csv --drawbars $d; done
```

```bash
uv run python tools/organ_b3_fw_keys.py build docs/research/data/bass-fw-keys.csv --third state-h1.csv bass-state-{800000000,080000000,008000000,000800000,000080000,000008000,000000800,000000080,000000008}.csv
```

Voice words: `organ_bass_voice.py capture --keys a:b` for each group of five keys (24:28 .. 104:108) with `--harmonic 0` and `1`, `table`, then `delta bass-voice-slots.csv h1.csv bass-voice-perc3.csv`.

```bash
cargo test -p nord-core --lib -- b3_
```

## Implications

- The opt-in Bass stage now follows the layer's drawbars (default layer `888000000`, before: always `888888888`) and percussion harmonic. Its output changes with `--b3-bass-processor on`; the default render does not.
- A chord that reaches `G > 0.9375` sounded slightly louder than the firmware in both firmware organ stages; fixed.

## Follow-ups

> **Superseded path (2026-12-22):** these tables come from record 0's drawbar items, which a real B3 Bass note-on does not call ([organ-keydown-gain](organ-keydown-gain.md) s6). The real items and their level source are in s7 there. Items 1 to 3 describe the old path, so the recapture comes first.

1. Voice records per drawbar group (which slots each group takes).
2. Key-up `G` resync: the idle rebuild left `G` 19 % above the replay (0.0107 against 0.0090, about 0.01 dB, [organ-farfisa-bass](organ-farfisa-bass.md) s12); law not decoded.
3. Voice record jitter; line levels do not depend on it (s14).
4. A B3 Bass hardware clip and the default decision (owner).
