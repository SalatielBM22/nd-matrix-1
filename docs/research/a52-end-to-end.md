# A:52 Stereo Wah Clav end to end: fast engine against the exact LLE

- **Checked:** 2026-11-28 (`origin/main` `84a2332`, OS v1.66)
- **Sources (local, never committed):** factory restore `.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b` (`Program/Bank A/Stereo Wah Clav.ns4p`, `Piano/Clavinet/Clavinet D6  6.1.npno`); `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin`; `target/DSP/dsp_image_{0..4}_*.bin`; `target/oled/eeprom.bin` (factory restore EEPROM); `target/bulk/boot_log.jsonl` (Python boot capture). Code: `ns4 render-patch`, `lle_engine_run` (new `--cc`, `--boot-log`, `--volume`), `a52_chain` (new, counters only), `tools/wav_stats.py` (new). Background: [lle-engine-run](lle-engine-run.md), [lle4-live-audio](lle4-live-audio.md), [piano-sound-load](piano-sound-load.md), [lle-assumptions-audit](lle-assumptions-audit.md), [keybed-link](keybed-link.md) (PR #738), PR #736 (hw-compare).
- **Question:** Rendering the same MIDI through the fast engine and the exact LLE on one real factory program, how far apart are the WAVs, and if the exact engine is silent, where does the chain break first?

## 1. Answer

| Item | Result | Tag |
|---|---|---|
| Fast engine | audible: peak -13.1 / -14.8 dBFS (L/R), RMS -31.2 dBFS, 4.5 s, 216,000 frames at 48 kHz | EMPIRICAL (run) |
| Exact LLE, same MIDI | **digital silence**: 195,312 of 195,312 host frames are exactly 0.0, every node input and output 0.0, no non-finite sample; same with the recorded boot stream and a volume event (section 4) | EMPIRICAL (run) |
| Fast against exact | **no comparison exists**: one side is zero, so level, shape, envelope and stereo error are undefined (`audio_compare` needs equal rates and a non-silent reference; `tools/wav_stats.py` returns `shape_error_db: null`) | EMPIRICAL |
| First break | **the sound is never bound.** After the boot the firmware's volume scan finds no library file: 0 of the 120 pool sound objects are loaded, `core select` `0xC00AAA58` and the binder `0xC00A3988` are never called, `[core+4]` = 0, and a note-on never enters the key path `0xC00B6948` | EMPIRICAL (counters, section 3) |
| A second, separate break | `lle_engine_run` without `--boot-log` and `--volume` is silent on **every** program, organ included (D265); with them the organ control `B3 Old Forest` is audible (host peak 0.014963, 7,230 of 10,852 frames non-zero) | EMPIRICAL (run) |

So the order of the blockers is: (1) boot stream and master volume (fixable by flags now), then (2) the unbound piano sound (needs the library, OQ49), then (3) whatever sends the key-flag and weight words after a bound note-on (OQ50, not reachable yet).

## 2. Setup

Program: the factory file `Stereo Wah Clav` (Bank A, location index 33 in the file header; "A:52" is the label of the video list used by PR #736, not the location). It selects `Clavinet D6 6.1` (piano A) and `White Grand XL 6.3` (piano B) (`ns4 render-patch` prints the sound refs).

MIDI (identical in both engines; times in seconds, 24 kHz engine ticks = seconds x 24,000; velocity 100, channel 1):

| Event | Notes | On to off (s) |
|---|---|---|
| single | 60 | 0.2 to 0.6 |
| single | 64 | 0.8 to 1.2 |
| single | 67 | 1.4 to 1.8 |
| chord | 55 + 60 + 64 | 2.2 to 2.8 |
| sustain pedal (CC 64) | down at 3.2, up at 4.4 | note 62 at 3.3 to 3.5 |

Fast: `ns4 render-patch "Program/Bank A/Stereo Wah Clav.ns4p" --backup <ns4b> --events events.json --wav fast.wav`. Exact: `lle_engine_run --dir IMG --ticks 108000 --note-on ... --cc 76800:64:127 ... --npno clavinet_d6.npno --wav lle_raw.wav` with `IMG` built as in [lle4-live-audio](lle4-live-audio.md) s5 and the EEPROM from `tools/arm_program_load.build_image(eeprom, program, name)`; the Clavinet `.npno` is bound to the SMP chip. All files stay under git-ignored `target/a52/`.

## 3. Bisect of the exact chain (counters only)

`a52_chain` boots `Arm0` with the program EEPROM, counts entries of nine firmware functions with `Hook::Count` (a new hook kind: counts and records `r0..r3`, then runs the instruction normally) and reads the sound-object state from the ARM heap. No DSP chip runs. Run: `a52_chain --dir IMG --ticks 3000 --note-on 1500:60:100`.

| Stage | Counter | A:52 EEPROM | Factory EEPROM (no program) |
|---|---|---|---|
| Boot | virtual instructions | 232,425,726 | 232,822,686 |
| Sound managers (vtable `0xC02B06D0`) | heap scan hits | 2 (`0x90C03CA0`, `0x90C03CB0`) | same |
| Sound pool | objects with vtable `0xC02AE808` / with a non-zero id (`[P+0x6420]`) | 120 / **0** | 120 / **0** |
| Library file read `0xC0094EA0` | calls | 18 | 18 |
| Library directory lookup `0xC0096264` | calls | 16 | 16 |
| Pool reset and volume scan `0xC00BA74C` / `0xC00BA1F8` | calls | 1 / 2 | 1 / 2 |
| Load one file `0xC00BA99C` | calls | **0** | 0 |
| Core select `0xC00AAA58`, binder `0xC00A3988` | calls | **0**, 0 | 0, 0 |
| `[core+4]`, `[core+8]` | words | 0, 0 | 0, 0 |
| Note-on 60 at tick 1500: key path DSP post `0xC00B6948`, piano voice start `0xC00A9274` | calls | 0, 0 | 0, 0 |
| ARM to DSP messages in 3,000 ticks (comm 0, 1, 2, 4) | count | 3,797 / 8,105 / 1,824 / 1,516 | 3,749 / 8,234 / 1,824 / 1,516 |

Reading:

1. The recalled program changes the message stream (comm 0 and 1 differ), so the EEPROM program is read. Whether the firmware decodes it into the right sections is not checked here (the Python harness does it in `tools/arm_program_load.py`).
2. The firmware does scan the library (pool reset, two volume scans, 16 lookups, 18 reads) but the storage behind it returns nothing: zero `op 1` loads, zero loaded pool objects. In the Python harness this is exactly what `LibraryStub` replaces ([piano-sound-load](piano-sound-load.md) s1); the Rust `Arm0` has no storage model.
3. With an empty pool nothing can be selected, so `[core+4]` stays 0 and a note-on dies before the key path. That is the `[core+4]==0` of PR #738 / #736, now with the cause one level lower: the **library is empty**, not the program recall.
4. The same counters for the factory EEPROM are identical, so this is not specific to A:52; every piano program is affected.
5. Heap addresses of the Python harness (`0x90BF53D0`) differ from the Rust boot by `0xE8D0` (managers and first pool object shift together), so `a52_chain` finds the managers by their vtable word and takes the core object at manager 0 + `0x30` (the Python layout, ASSUMED to hold in the Rust boot; the word read there is 0 in both cases, and the stronger evidence is the 0 calls of `0xC00AAA58` and `0xC00A3988`).

## 4. The LLE output, and the controls

| Run | Ticks | pno1 out peak | fx1 out peak | Host frames non-zero / total |
|---|---|---|---|---|
| A:52, MIDI above, no boot log | 108,000 | 0 | 0 | 0 / 195,312 |
| A:52, MIDI above, `--boot-log` + `--volume 127` | 108,000 | 0 | 0 | 0 / 195,312 (16 MIDI events, 97,309 ARM messages) |
| A:52, one note, `--boot-log` + `--volume 127` | 12,000 | 0 | 0 | 0 / 21,700 |
| control `B3 Old Forest`, one note, `--boot-log` + `--volume 127` | 6,000 | 0.099016 | 0.014963 | 7,230 / 10,852 |
| control `B3 Chords n Solo`, same | 12,000 | 0.073293 | 0 | 0 / 21,700 |

The `B3 Old Forest` row reproduces [lle4-live-audio](lle4-live-audio.md) s3 to the printed digits (0.099016, 0.014963, first non-zero tick 1,809). The `B3 Chords n Solo` row reproduces its documented "FX1 outputs nothing without an enabled effect" (pno1 peak 0.069128 there for 6,000 ticks). So the harness is the one that produced the existing audible organ render, and A:52 is silent where it works. The 108,000-tick runs took 619.5 s and 619.9 s (137.7x slower than real time, 4.5 s virtual, DSP bus 97 % of it).

## 5. Fast engine numbers (for the day a comparison exists)

`python tools/wav_stats.py fast.wav` (EMPIRICAL, one render):

| Metric | Value |
|---|---|
| Frames, rate | 216,000 at 48 kHz (4.5 s) |
| Peak | -13.1 dBFS L, -14.8 dBFS R |
| RMS | -31.2 dBFS both channels |
| RMS per 0.5 s block (dBFS) | -33.7, -31.2, -30.4, -27.7, -29.1, -33.5, -34.3, -31.8, -34.3 |
| Spectral centroid per block with signal | 636 Hz to 1,389 Hz (the wah sweep) |
| Mean band level (dB, relative) | 50-200 Hz -18.0; 200-800 Hz +7.5; 800-3,200 Hz -17.3; 3,200-8,000 Hz -41.4; 8-16 kHz -60.5 |
| L/R correlation | -0.03 (the stereo wah decorrelates the channels) |
| Exactly-zero frames | 4.45 % (the lead-in before the first note) |

## 6. What this does not show

- The boot stream comes from the Python harness (`Studio Grand` EEPROM), not from `Arm0`; it is assumed program independent ([lle4-live-audio](lle4-live-audio.md) s4). The A:52 run with it is silent for the other reason (unbound sound), so this does not touch the result.
- The 18 reads and 16 lookups were counted, not decoded: what they asked for (which volume, which file names) is open (OQ49).
- A bound sound is not shown to be enough: the Python harness gets 58 messages after a bound note-on ([piano-sound-load](piano-sound-load.md) s3), none of them proved to be the key-flag and weight words PNO core 1 needs. OQ50.
- Pedal: the exact run sends CC 64 (UART2), but the key path is never reached, so the pedal is not exercised either.
- One 4.5 s run per engine. No determinism check across runs here (the engine's own digest equality is in [lle-engine-run](lle-engine-run.md)).

## Implications

- No fast-versus-exact WAV comparison exists until the sound library is served to the ARM. A piano or Clav program in the exact LLE needs (a) the recorded boot stream and a volume event (now `--boot-log` / `--volume`), (b) a library the firmware's loader accepts so the pool objects load, (c) a select of the sound for the recalled program, (d) whatever sends the key words after (c).
- Step (b) is a self-contained piece of work: a native equivalent of the Python `LibraryStub` as `Hook` variants over the two functions `0xC0094EA0` and `0xC0096264`, serving the factory `.npno` files from the local backup. It stays out of the product here (D20: no sound data in the repository; the file is read at run time).
- The organ path already works end to end with these flags, so an organ program is the first candidate for a real fast-versus-exact null test (`B3 Old Forest`: 7,230 non-zero frames), independent of the piano library.

## Follow-ups

1. Native library stub for `Arm0` (OQ49), then re-run `a52_chain` and look for `[core+4]` != 0 and the key path calls.
2. Re-run this render when (1) lands; the commands above need no change; add the audio_compare numbers to section 5.
3. `B3 Old Forest` fast-versus-exact comparison now (audible exact render exists), with the 43.4 kHz to 48 kHz resampling.
4. Merge `--boot-log` into the default `lle_engine_run` path once `nord-arm` captures the real EMIFA ports (D265 follow-up), so no flag is needed.
