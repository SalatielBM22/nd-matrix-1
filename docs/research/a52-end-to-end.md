# A:52 Stereo Wah Clav end to end: fast engine against the exact LLE

- **Checked:** 2026-11-28 (`origin/main` `84a2332`, OS v1.66)
- **Sources (local, never committed):** factory restore `.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b` (`Program/Bank A/Stereo Wah Clav.ns4p`, `Piano/Clavinet/Clavinet D6  6.1.npno`); `target/fw_unpacked/bank0_CODE.bin`, `bank0_SRAM.bin`; `target/DSP/dsp_image_{0..4}_*.bin`; `target/oled/eeprom.bin` (factory restore EEPROM); `target/bulk/boot_log.jsonl` (Python boot capture). Code: `ns4 render-patch`, `lle_engine_run` (new `--cc`, `--boot-log`, `--volume`), `arm_sound_probe` (new, counters only), `tools/wav_stats.py` (new). Background: [lle-engine-run](lle-engine-run.md), [lle4-live-audio](lle4-live-audio.md), [piano-sound-load](piano-sound-load.md), [lle-assumptions-audit](lle-assumptions-audit.md), PR #736 (hw-compare), PR #738 (keybed link, not merged when this was written).
- **Question:** Rendering the same MIDI through the fast engine and the exact LLE on one real factory program, how far apart are the WAVs, and if the exact engine is silent, where does the chain break first?

## 1. Answer

> **Superseded in part by [a52-library-bind](a52-library-bind.md) section 6.** The exact-silent results of sections 1 and 4 and of the matched attempt below are the configuration "bind at tick 0, no SMP post-stage write". Writing the six SMP post-stage words makes the first note audible and the bind timing does not matter, so the causes named for the silence in this document (unbound sound, library, EEPROM) are not what keeps the exact side silent; the measurements stay.

| Item | Result | Tag |
|---|---|---|
| Fast engine | audible: peak -13.1 / -14.8 dBFS (L/R), RMS -31.2 dBFS, 4.5 s, 216,000 frames at 48 kHz | EMPIRICAL (run) |
| Exact LLE, same MIDI | **digital silence**: 195,312 of 195,312 host frames are exactly 0.0, every node input and output 0.0, no non-finite sample; same with the recorded boot stream and a volume event (section 4) | EMPIRICAL (run) |
| Fast against exact | **no comparison exists**: one side is zero, so level, shape, envelope and stereo error are undefined (`audio_compare` needs equal rates and a non-silent reference; `tools/wav_stats.py` returns `shape_error_db: null`) | EMPIRICAL |
| First break | **no sound library is served and nothing binds.** 0 of the 120 pool sound objects hold a file (id word `0xFFFFFFFF` in all 120), `core select` `0xC00AAA58` and the binder `0xC00A3988` are never called, `[core+4]` = 0, and a note-on reaches the key object (`0xC00BC7AC`, 1 call) but never the key path DSP post `0xC00B6948` | EMPIRICAL (counters, section 3). Cause chain "library empty, therefore select is never called": ASSUMED (section 3, reading 3) |
| A second, separate break | `lle_engine_run` without `--boot-log` and `--volume` is silent on **every** program, organ included (D265); with them the organ control `B3 Old Forest` is audible (host peak 0.014963, 7,230 of 10,852 frames non-zero) | EMPIRICAL (run) |

So the order of the blockers is: (1) boot stream and master volume (fixable by flags now), then (2) the unbound piano sound (needs the library, OQ49), then (3) whatever sends the key-flag and weight words after a bound note-on (OQ50, not reachable yet).

## 2. Setup

Program: the factory file `Stereo Wah Clav` (Bank A, location index 33 in the file header; "A:52" is the label of the video list used by PR #736, not the location). It selects `Clavinet D6 6.1` (piano A) and `White Grand XL 6.3` (piano B) (`ns4 render-patch` prints the sound refs).

MIDI (`events.json` below for the fast engine, the same ticks as `--note-on`/`--cc` for the exact one; times in seconds, 24 kHz engine ticks = seconds x 24,000; velocity 100, channel 1):

| Event | Notes | On to off (s) |
|---|---|---|
| single | 60 | 0.2 to 0.6 |
| single | 64 | 0.8 to 1.2 |
| single | 67 | 1.4 to 1.8 |
| chord | 55 + 60 + 64 | 2.2 to 2.8 |
| sustain pedal (CC 64) | down at 3.2, up at 4.4 | note 62 at 3.3 to 3.5 |

`events.json`:

```json
{"events":[
{"midi":60,"onset_s":0.2,"offset_s":0.6,"velocity":100},
{"midi":64,"onset_s":0.8,"offset_s":1.2,"velocity":100},
{"midi":67,"onset_s":1.4,"offset_s":1.8,"velocity":100},
{"midi":55,"onset_s":2.2,"offset_s":2.8,"velocity":100},
{"midi":60,"onset_s":2.2,"offset_s":2.8,"velocity":100},
{"midi":64,"onset_s":2.2,"offset_s":2.8,"velocity":100},
{"midi":62,"onset_s":3.3,"offset_s":3.5,"velocity":100}
],"pedal":[{"t":3.2,"value":127},{"t":4.4,"value":0}]}
```

Exact ticks: notes at 4800/14400, 19200/28800, 33600/43200, chord 52800/67200, pedal `--cc 76800:64:127` and `--cc 105600:64:0`, note 62 at 79200/84000.

IMG recipe (all local, nothing committed; paths under git-ignored `.reference/` and `target/`). The DSP and ARM images follow [lle4-live-audio](lle4-live-audio.md) s5 with `target/a52/img` in place of `.reference/img`; the EEPROM carries the program:

```bash
python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/a52/dsp
for p in "0_FX FX" "1_PNO PNO" "2_ORG ORG"; do set -- $p; python tools/ns4_dsp_ldr.py target/a52/dsp/dsp_image_$1.bin --sram target/a52/img/$2; done
python tools/ns4_dsp_raw.py target/a52/dsp/dsp_image_3_SY1SY2.bin --sram target/a52/img/SY/core1_sram.bin
python tools/ns4_dsp_raw.py target/a52/dsp/dsp_image_4_SMP.bin --sram target/a52/img/SMP/core1_sram.bin
mkdir -p target/a52/img/arm && cp target/fw_unpacked/bank0_{CODE,SRAM}.bin target/a52/img/arm/
# program EEPROM: store a patch into the booted state, then put the .ns4p into the image
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out target/oled/eeprom.bin
python -c "import sys; sys.path.insert(0,'tools'); import arm_program_load as a, pathlib as P; P.Path('target/a52/img/arm/eeprom.bin').write_bytes(a.build_image(P.Path('target/oled/eeprom.bin').read_bytes(), P.Path('target/a52/stereo_wah_clav.ns4p').read_bytes(), 'Stereo Wah Clav'))"
```

`stereo_wah_clav.ns4p` comes out of the factory backup with `ns4 backup <ns4b> --list ns4p` (find the entry) and `ns4 backup <ns4b> --extract <entry> target/a52/stereo_wah_clav.ns4p`. The factory-EEPROM control uses `target/oled/eeprom.bin` as `arm/eeprom.bin` instead. The boot stream for `lle_engine_run --boot-log` is `target/bulk/boot_log.jsonl` (`tools/arm_bulk_tables.py capture`, lle4-live-audio s5).

Fast: `ns4 render-patch "Program/Bank A/Stereo Wah Clav.ns4p" --backup <ns4b> --events events.json --wav fast.wav`. Exact: `lle_engine_run --dir IMG --ticks 108000 --note-on ... --cc 76800:64:127 ... --npno clavinet_d6.npno --wav lle_raw.wav` with `IMG` built by the recipe below; the Clavinet `.npno` is bound to the SMP chip. All files stay under git-ignored `target/a52/`.

## 3. Bisect of the exact chain (counters only)

`arm_sound_probe` boots `Arm0` with the program EEPROM, counts entries of twelve firmware functions with `Hook::Count` (a new hook kind: counts and records `r0..r3`, then runs the instruction normally) and reads the sound-object state from the ARM heap. No DSP chip runs. Run: `arm_sound_probe --dir IMG --ticks 3000 --note-on 1500:60:100`.

| Stage | Counter | A:52 EEPROM | Factory EEPROM (no program) |
|---|---|---|---|
| Boot | virtual instructions | 232,425,726 | 232,822,686 |
| Sound managers (vtable `0xC02B06D0`) | heap scan hits | 2 (`0x90C03CA0`, `0x90C03CB0`) | same |
| Sound pool | objects with vtable `0xC02AE808` (heap scan, stride-free) / id word `[P+0x6420]` = `0xFFFFFFFF` (unloaded) / loaded | 120 / 120 / **0** | 120 / 120 / **0** |
| Library file read `0xC0094EA0` | calls | 18 | 18 |
| Library directory lookup `0xC0096264` | calls | 16 | 16 |
| Pool reset and volume scan `0xC00BA74C` / `0xC00BA1F8` | calls | 1 / 2 | 1 / 2 |
| Loader dispatch `0xC00C0444` (manager, op) | calls | **0** | 0 |
| Load one file `0xC00BA99C` | calls | **0** | 0 |
| Core select `0xC00AAA58`, binder `0xC00A3988` | calls | **0**, 0 | 0, 0 |
| `[core+4]`, `[core+8]` | words | 0, 0 | 0, 0 |
| Note-on 60 at tick 1500: MIDI note-on handler `0xC0085630` (control) | calls | 1 (args note `0x3C`, velocity `0x64`) | 1 |
| same: key object slot 3 `0xC00BC7AC` (control) | calls | 1 | 1 |
| same: key path DSP post `0xC00B6948`, piano voice start `0xC00A9274` | calls | **0**, 0 | 0, 0 |
| ARM to DSP messages in 3,000 ticks (comm 0, 1, 2, 4) | count | 3,797 / 8,105 / 1,824 / 1,516 | 3,749 / 8,234 / 1,824 / 1,516 |

Reading:

1. The pool probe walks the 120 objects found by the vtable scan (an earlier version followed the Python harness pointer chain, whose second hop is 0 in the Rust boot). The recalled program changes the message stream (comm 0 and 1 differ), so the EEPROM program is read. Whether the firmware decodes it into the right sections is not checked here (the Python harness does it in `tools/arm_program_load.py`).
2. The firmware runs its library scan (pool reset, two volume scans, 16 lookups, 18 reads) and ends with zero `op 1` loads and zero loaded pool objects. The firmware's return registers are now captured at the lookup and read epilogues: every one of the 16 lookup and 18 read returns has r0 = 0, whose meaning is unknown (the served-library stub uses 0 for "served"; [a52-library-bind](a52-library-bind.md) s3). The Python harness serves the files through `LibraryStub` ([piano-sound-load](piano-sound-load.md) s1); the Rust harness here serves none, so this is a harness omission first, and whether `Arm0` itself mishandles a served library is untested.
3. `[core+4]` stays 0 and the key path DSP post is not entered. The step "empty pool, therefore select is never called" is ASSUMED: the Python flow calls `select_sound` itself (`tools/arm_program_touch.py:124`) and [piano-sound-load](piano-sound-load.md) s2 does not decode the firmware's own callers of `0xC00AAA58`, so 0 calls would be expected with or without a library. What is measured: nothing loads, nothing selects, nothing binds. What triggers the select on a program recall is OQ49.
   Positive control: the same probe sees the note arrive (`0xC0085630`, note 60, velocity 100) and, for the piano program, the key object (`0xC00BC7AC`); the organ program `B3 Old Forest` reaches the first only (0 calls at `0xC00BC7AC`), as the piano and organ key paths differ. The unit tests also cover a pool with loaded objects and a bound `[core+4]` on synthetic memory.
4. The same counters for the factory EEPROM are identical, so this is not specific to A:52; every piano program is affected.
5. Heap addresses of the Python harness (`0x90BF53D0`) differ from the Rust boot by `0xE8D0` (managers and first pool object shift together), so `arm_sound_probe` finds the managers by their vtable word and takes the core object at manager 0 + `0x30` (the Python layout, ASSUMED to hold in the Rust boot; the word read there is 0 in both cases, and the stronger evidence is the 0 calls of `0xC00AAA58` and `0xC00A3988`; neither shows binding is impossible, see reading 3).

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

> **Superseded in part by [a52-library-bind](a52-library-bind.md) section 6.** The exact-silent results of sections 1 and 4 and of the matched attempt below are the configuration "bind at tick 0, no SMP post-stage write". Writing the six SMP post-stage words makes the first note audible and the bind timing does not matter, so the causes named for the silence in this document (unbound sound, library, EEPROM) are not what keeps the exact side silent; the measurements stay.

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

### Matched full-run fast versus exact attempt (silent exact side)

The full 4.5 s fast render was scored with `tools/wav_stats.py`. The exact harness received the same note and pedal sequence as section 2 and ran all 108,000 ticks (`--note-on` / `--note-off` / `--cc` as in section 2, `--boot-log`, `--volume 127`, `--library` and `--npno` with the Clavinet D6 file; the library binds at tick 0, before the run). EMPIRICAL for these two renders, one run each. Fast metrics reproduce the table above: 216,000 frames at 48 kHz, peak -13.092 / -14.762 dBFS, RMS -31.176 / -31.165 dBFS, centroid 635.6-1,389.5 Hz, L/R correlation -0.0285.

The exact WAV holds 195,312 stereo frames at a 43,402 Hz header rate (4.500069 s) and every sample is zero. Peak and RMS sit at the tool's -180 dBFS floor, centroid and correlation are undefined, and all bands are at the -300 dB floor. The SMP output first differs from 0 at tick 4,345 (before the first note). The fast program also references Piano B White Grand XL while this exact run bound only Piano A Clavinet D6, so the two sides are not layer-complete.

For `audio_compare` the exact WAV was resampled with `tools.hw_compare_core.resample_to` (32-tap Kaiser-windowed sinc, beta 8; ASSUMED filter choice) to 48 kHz from the frame clock 43,402.34375 Hz (ratio 12,288 / 11,111). The resampled file has 216,001 frames and the comparator trims the extra frame. It exits with `pass: false`, verdict `silence_gap`, correlation 0, lag 0 and a capped best gain of -120 dB. The reported peak and RMS differences (102.092 dB and 85.694 dB) are floor and cap artifacts of the silent reference, not timbre or shape-error scores. Before resampling, `wav_stats` reports a rate mismatch.

**Cause of the silence (corrected).** This section does not claim that the silence comes from a stale EEPROM or an early bind. The `img` EEPROM used here is byte-identical to one rebuilt with `arm_program_load.build_image(factory_eeprom, stereo_wah_clav.ns4p, "Stereo Wah Clav")` (sha1 `5f6ab75dc3...`, checked in the review of the earlier PR #763), so the program was recalled. Re-measured on a later code base, binding at tick 0 or at tick 900 gives the same silent SMP output without extra input, and writing the six SMP post-stage gate words gives an audible first note (diagnosis PR #782, `a52-library-bind.md` s6). This run is that "bind at tick 0, no gate write" configuration. OQ50 stays open and no fidelity score can come from a silent reference.

## 6. What this does not show

- The boot stream comes from the Python harness (`Studio Grand` EEPROM), not from `Arm0`; it is assumed program independent ([lle4-live-audio](lle4-live-audio.md) s4). The A:52 run with it is silent for the other reason (unbound sound), so this does not touch the result.
- The 18 reads and 16 lookups were counted, not decoded, and their return values were not captured here. A follow-up captures them (all r0 = 0, meaning unknown, [a52-library-bind](a52-library-bind.md) s3); what they asked for (which volume, which file names) is open (OQ49).
- A bound sound is not shown to be enough: the Python harness gets 58 messages after a bound note-on ([piano-sound-load](piano-sound-load.md) s3), none of them proved to be the key-flag and weight words PNO core 1 needs. OQ50.
- Pedal: the exact run sends CC 64 (UART2), but the key path is never reached, so the pedal is not exercised either.
- One 4.5 s run per engine. No determinism check across runs here (the engine's own digest equality is in [lle-engine-run](lle-engine-run.md)).

## Implications

- No fast-versus-exact WAV comparison exists until the sound library is served to the ARM. A piano or Clav program in the exact LLE needs (a) the recorded boot stream and a volume event (now `--boot-log` / `--volume`), (b) a library the firmware's loader accepts so the pool objects load, (c) a select of the sound for the recalled program, (d) whatever sends the key words after (c).
- Step (b) is a native equivalent of the Python `LibraryStub` as `Hook` variants over the two functions `0xC0094EA0` and `0xC0096264`, serving a `.npno` read at run time (D20: no sound data in the repository). It is not part of this PR; it landed in the follow-up draft PR #746 ([a52-library-bind](a52-library-bind.md): the sound binds and a note reaches voice start, still silent).
- The organ path already works end to end with these flags, so an organ program is the first candidate for a real fast-versus-exact null test (`B3 Old Forest`: 7,230 non-zero frames), independent of the piano library.

## Follow-ups

1. Native library stub for `Arm0` (OQ49): done in #746 ([a52-library-bind](a52-library-bind.md)); `[core+4]` != 0 and the key path is entered, the render is still silent (OQ50).
2. Re-run this render when (1) lands; the commands above need no change; add the audio_compare numbers to section 5.
3. `B3 Old Forest` fast-versus-exact comparison now (audible exact render exists), with the 43.4 kHz to 48 kHz resampling.
4. Merge `--boot-log` into the default `lle_engine_run` path once `nord-arm` captures the real EMIFA ports (D265 follow-up), so no flag is needed.
