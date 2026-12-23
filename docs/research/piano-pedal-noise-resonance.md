# Piano pedal noise and string resonance in the firmware

- **Checked:** 2026-12-23
- **Sources (local, never committed):** OS v1.66 `bank0_CODE.bin` (listed with capstone), the 38 `.npno` files of the factory backup, the ARM harness (`arm_keydown.build_rig`, sounds loaded with `arm_piano_load`). The probe scripts were scratch files and are not committed, so harness runs below are EMPIRICAL.
- **Question:** the core makes pedal noise from random noise and string resonance from 12 resonators (`piano.rs`). What does the firmware do, and are the pedal sounds recorded?

No code or default changed. Neither effect can be ported yet (s5).

## 1. Pedal noise is a recording in a companion file

| # | Finding | Tag |
|---|---|---|
| 1 | Byte `0x44` of a `.npno` file is the sound category: 1 EGrand, 2 tine electric (EP1..EP9), 3 Wurlitzer, 4 Clavinet, 5 grand, 6 upright, 7 harpsichord, 14 / 15 digital, 16 mallet. The pool object holds it at `[sound + 0x6424]` | EMPIRICAL (38 files; object read for categories 3, 4, 5, 6, 15); the field is documented in [piano-sound-load](piano-sound-load.md) s4 |
| 2 | Selecting a sound (`0xC00AAA58`) loads it into slot 0 (`[core + 4]`), clears slot 1 (`[core + 8]`), then searches the second list `[core + 0x14]` for a companion of category 10 (for a grand), 11 (upright) or 12 (tine electric) and loads it into slot 1 | VERIFIED (listing `0xC00AAB04..0xC00AAE20`) |
| 3 | `0xC00BC334` (vtable `0xC02B0750`, offset `0x30`) builds a release voice (voice flags `0x200`) only when slot 1 holds a sound and `[core + 0x361] != 0`, with the gain `[core + 0x364]` | VERIFIED (listing) |
| 4 | With a copy of a grand patched to category 10 loaded next to it, slot 1 is filled and a direct call of `0xC00BC334` starts a voice. Without a companion it starts none | EMPIRICAL (harness) |
| 5 | No category 10, 11 or 12 file is in the factory backup (38 `.npno`, no `.npdl`). The firmware knows the extension `npdl` in its file list (`0xC00B93D8`, string `0xC02AE080`) | EMPIRICAL (archive listing), VERIFIED (string, listing) |

Reading (ASSUMED): the companion is the `.npdl` file and holds the recorded pedal sounds. It lives in the instrument's piano flash and the backup does not export it. That matches the manual: Pedal Noise applies to grand, upright and tine sounds.

## 2. Menu gains

| Menu | Store | Tag |
|---|---|---|
| `Piano Pedal Noise Level` (id `0x8B`) | `10^(dB/20) * 786432` (0.09375 in Q23) at `[core + 0x364]`, 4 objects | VERIFIED (listing `0xC011C90C..0xC011C978`) |
| `Piano String Res Level` (id `0x8C`) | `10^((dB + [core + 0x358] + [core + 0x35C]) / 20) * 2^23` per layer at `0xC0539584` | VERIFIED (listing `0xC011C890..0xC011C904`) |

`0xC0539580` is written by id `0x35` (fine tune), not by `0x8B` (the dispatch compares at `0xC011C7A8..0xC011C7C8`; VERIFIED, listing). [organ-tone-source](organ-tone-source.md) said otherwise and is corrected.

## 3. Pedal noise trigger

`0xC00BAAB4` (vtable offset `0x10`) sends an event with kind 1 to `0xC00BC334` and kind 0 to `0xC00BBAA4`, passing a key number (VERIFIED, listing `0xC00BAAB4..0xC00BAAE0`). Its caller was not found (ASSUMED: the analog pedal input). `CC64`, `CC66`, `CC67`, `CC4`, `CC11` and `CC1` over UART2 do not reach it (EMPIRICAL, harness, uncommitted script).

## 4. String resonance

**Prior work.** [piano-extra-voices](piano-extra-voices.md) s1..s4 found that with `CC64` = 127 the firmware makes the same level calls as with the pedal up: same stroke records, gains and voice count on 38 of 38 factory sounds (VERIFIED there). The same note finds that `.npno` files carry damper-down strokes (kind 1), and that grands and uprights start one as an extra voice on every note-on, pedal up or down. So the pedal does not add a voice at note-on, and the damper-down strokes are not by themselves a String Res effect.

| Finding | Tag |
|---|---|
| `0xC00C07D8` rewrites the gain `[voice + 0x2C]` of voices with `[voice + 0x18] & 0xC0` and recomputes the level of s2 | VERIFIED (listing) |
| A normal note-on voice has flags `0x1A0`, so this mask does not single out resonance voices | EMPIRICAL (harness, one sound) |
| `0xC00AD77C` takes a path at `0xC00AD8D4` when `[core + 0x2C7]` and `[core + 0x2C6]` are set and `[sound + 0x5F13 + key]` and a `[core + 0x246]` table allow it | VERIFIED (listing) |
| Both bytes read 1 after boot, and a note with `CC64` down went through that path | EMPIRICAL (harness, uncommitted script, one run) |

**Unreconciled.** The path at `0xC00AD8D4` may be the builder of the extra voice above (ASSUMED). The stroke kind it looked up read 0 in the harness, while the extra voice of a grand is kind 1; the field read may not be the kind. No DSP-side sympathetic resonance was traced.

## 5. What is missing

| Effect | Missing |
|---|---|
| Pedal noise | The companion files (from an instrument's piano flash); the caller of `0xC00BAAB4` and the key numbers it passes (which recording is pedal down, which is up) |
| String resonance | Where `String Res` acts on the voices of [piano-extra-voices](piano-extra-voices.md); whether the path at `0xC00AD8D4` is their extra voice; whether the DSPs add a simulated resonance (`pno-module-chain.md`, `0x121E2B`) |

## Implications

- The noise thump in `piano.rs` imitates a recording; a port needs the companion files, and a synthetic replacement would stay invented.
- The 12 resonators stay as they are.

## Follow-ups

1. Get a `.npdl` file (Nord Sound Manager or a flash dump of an owned instrument) and run s1 row 4 with it.
2. Find the caller of `0xC00BAAB4` in the pedal input task (analog pedal, not MIDI).
3. Log the voices of a pedal-down note-on with `[core + 0x2C6]` toggled.
