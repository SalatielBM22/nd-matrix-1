# Piano pedal noise and string resonance in the firmware: first pass

- **Checked:** 2026-12-23
- **Sources (local, never committed):** OS v1.66 `bank0_CODE.bin` (listed with capstone), the 38 `.npno` files of the factory backup (stroke headers only), the ARM harness (`arm_keydown.build_rig` with `Velvet Grand` loaded as in `tools/arm_piano_dyncomp.py`). The probe scripts were scratch files and are not committed, so the runs below are EMPIRICAL.
- **Question:** the core makes pedal noise from random noise and string resonance from 12 resonators (`piano.rs`). What does the firmware do, and are the pedal sounds recorded in the `.npno` files?

No code or default changed, and nothing is ported yet.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | The factory `.npno` files hold three stroke types only: 0 (normal), 1 (pedal down, 13 acoustic sounds) and 2 (release). Audio pages are contiguous with no tail, and every key is in 21..108. **No separate pedal noise recording was found** | EMPIRICAL (header census of 38 files) |
| 2 | Menu `Piano Pedal Noise Level` (id `0x8B`) stores `10^(dB/20) * 786432` (0.09375 in Q23) at `[core + 0x364]` | VERIFIED (listing `0xC011C90C..0xC011C978`) |
| 3 | Menu `Piano String Res Level` (id `0x8C`) stores `10^((dB + [core + 0x358] + [core + 0x35C]) / 20) * 2^23` per layer at `0xC0539584` | VERIFIED (listing `0xC011C890..0xC011C904`) |
| 4 | `0xC00BC334` (vtable `0xC02B0750`, offset `0x30`) builds a voice with stroke type `0x200` (release) and the gain of row 2, when `[core + 8] != 0` and `[core + 0x361] != 0` | VERIFIED (listing) |
| 5 | A note-off builds its release voice through the same builder `0xC00AA520` with type `0x200` and velocity 64 | EMPIRICAL (one run) |

Reading (ASSUMED): pedal noise reuses release strokes through row 4, not a recording of the pedal.

## 2. What the harness runs showed

| Run | Result |
|---|---|
| CC64 127 then 0 over UART2, with a sound loaded | `0xC00BC334` is not reached |
| Direct call of `0xC00BC334` with `[core + 8]` forced to the sound pointer, keys 0..127 | two SMP messages, no voice: the stroke lookup `0xC00A8370` fails for every key |

The second row uses a forced flag, so it does not say what the instrument does.

## 3. String resonance

`0xC00C07D8` walks the voices of a sound and, for those with `[voice + 0x18] & 0xC0`, rewrites the gain `[voice + 0x2C]` from a level table; the same routine recomputes the gain of row 3 (listing). That these voices are the type 1 (pedal down) strokes is ASSUMED. No DSP side of a simulated sympathetic resonance was traced here.

## Implications

- Do not port either effect from this note: the pedal noise trigger and the string resonance voices are not proven.
- The invented thump and the 12 resonators stay as they are.

## Follow-ups

1. Find the caller of `0xC00BC334` (the sustain pedal input path, `Triple Pedal`), and what writes `[core + 8]`.
2. Find why `0xC00A8370` rejects the voice of row 4 (key argument, stroke class `[voice + 8] = 1`).
3. Name the voices with flags `0xC0`: log `[voice + 0x18]` at a pedal-down note-on.
4. Look for a simulated resonance on the DSPs (`pno-module-chain.md`, `0x121E2B`).
