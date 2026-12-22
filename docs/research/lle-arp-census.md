# LLE arpeggiator programs: why the six stayed silent in `lle_golden`, and their step time

- **Checked:** 2026-12-21 (`main` @ `9ecef0c` plus this change, OS v1.66, release build)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes), OS v1.66 container (fnv1a64 `5fd75f195e3671be` reproduced), golden image directory `.reference/lle166` built by the recipe of [organ-level-firmware-oracle](organ-level-firmware-oracle.md) s2 (plus `mkdir SY SMP` and `tools/ns4_dsp_raw.py` for their images), `lle_golden`, `lle_engine_run`, `arp_trace`. Read: [lle-synth-tap-census](lle-synth-tap-census.md), [lle-synth-voice-path](lle-synth-voice-path.md), [arp-fw-vs-native](arp-fw-vs-native.md). Data: [lle-arp-census.csv](data/lle-arp-census.csv) (6 rows, `tools/lle_arp_census.py`); derived numbers only (D20, D128). The vendor files were only read as data.
- **Question:** Why do 16th Note Bass, 5th Poly Arp, Boxxx, Dramatic Opening, Gradient Whl and Rudiments stay silent with `NS4_LLE_SYNTH_TAP=1`, and can the golden path sound them?

Tags follow `.agents/rules/provenance-in-code.md`. No default is changed (D22).

## 1. Short answer

1. **The golden path never returned the Master Clock position to the ARM.** `lle_engine_run --master-clock` already did (`return_feed::Feed::master_clock`); `lle_golden` had no equivalent. With the new opt-in `NS4_LLE_MASTER_CLOCK=1` (default off) all **6 of 6 sound** at the census run length (12,000 ticks). With it off, the same binary and inputs leave all 6 silent. EMPIRICAL (one run each).
2. **A held key is needed for a voice, not for the pattern.** Without a key the pattern player and listener run the same number of times, and the synth key handler runs 0 times.
3. **The golden arp steps at 120 BPM whatever the program's tempo.** `lle_golden` replays a boot log captured on another program. With that log the step is the native step times `tempo / 120`; with `lle_engine_run --keep-boot-ports` (the real recall) it matches the native step. Which recall word carries the tempo to PNO core 1 is **not traced**.

## 2. ARM arp path, feed off against on

Calls in 12,000 ticks, key 60 on at tick 1,500 and off at 7,500 (`--arm-count`, boot log replay, `--synth-tap`). Full counts: the CSV.

| Function | Role ([lle-synth-voice-path](lle-synth-voice-path.md)) | Feed off | Feed on | Feed on, no key |
|---|---|---|---|---|
| `0xC023DE74` | Master Clock position updater | 3,000 | 3,000 | 3,000 |
| `0xC023B3EC` | pattern player | 1 to 3 | 1,500 to 4,500 | same as with a key |
| `0xC0123A18` | pattern listener | 0 | 3 to 25 | same as with a key |
| `0xC01EC690` | synth key handler | 0 (Gradient Whl: 2) | 2 to 12 | 0 |

So the updater (the ARM's timer side) runs in the silent case too. The difference between the two columns is the one fed input, the position read over SPI (`0xC0011B60`). Gradient Whl's 2 key handler calls with the feed off are consistent with its two layers without an arpeggiator (Sample B and C, which the tap does not carry); this was not traced.

## 3. Levels (census path, 12,000 ticks, `pno-key`, tap on, feed on)

| Program | LLE lane peak / RMS (dBFS) | LLE host peak / RMS | Native peak / RMS | Status |
|---|---|---|---|---|
| 16th Note Bass | -0.9 / -12.5 | -47.7 / -59.4 | -25.9 / -36.4 | compared |
| 5th Poly Arp | -9.8 / -14.4 | -31.0 / -35.6 | none | audible_no_rms |
| Boxxx | -4.2 / -14.3 | -31.7 / -41.8 | -15.1 / -27.2 | compared |
| Dramatic Opening | -12.1 / -16.9 | -34.7 / -39.5 | -50.4 / -66.1 | compared |
| Gradient Whl | -6.8 / -14.3 | -34.3 / -41.8 | -7.1 / -19.1 | compared |
| Rudiments | +1.4 / -8.4 | -24.2 / -34.0 | -13.3 / -25.7 | compared |

The levels carry the unity-gain tap and are **not** parity numbers ([lle-synth-tap-census](lle-synth-tap-census.md) s4). The census native render of 5th Poly Arp has no level; why was not investigated (`arp_trace` does list its note events).

## 4. Step time against the native arpeggiator

Smallest gap between distinct note-ons of the arpeggiated layers, key 60 held, 30,000 ticks. LLE note-ons are the pno2 key words of `--dump-msgs` (window `0xC1D00..0xC1DFF`, EMPIRICAL); native note-ons come from `arp_trace`.

| Program | Tempo | Native step (ms) | LLE, boot log | LLE, boot ports |
|---|---|---|---|---|
| 16th Note Bass | 95 | 157.9 | 125.0 | 157.6 |
| 5th Poly Arp | 120 | 250.0 | 250.0 | 250.0 |
| Boxxx | 112 | 133.7 | 125.0 | 134.0 |
| Dramatic Opening | 135 | 111.1 | 125.0 | 111.0 |
| Gradient Whl | 118 | 127.1 | 125.0 | 127.0 |
| Rudiments | 112 | 66.9 | 62.3 | 67.0 |

With the real recall all 6 are within 0.4 ms of native. Note-on / note-off words on 16th Note Bass and Dramatic Opening are 2/3 of a step apart, as the firmware gate of [arp-gate-flag-trace](arp-gate-flag-trace.md). This compares the step only, not the note order or the phase. The LLE lists fewer onsets than the native engine on Rudiments; not diagnosed.

## 5. Reproduce

```bash
export CARGO_TARGET_DIR=target/ci
cargo build --release -p nord-tools --bin lle_golden --bin lle_engine_run --bin arp_trace -p nord-core --bin ns4
BK=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
# the census job over the six (a causes CSV holding only their six rows), feed off and on
(head -1 docs/research/data/lle-silent-causes.csv; grep -E ',(16th Note Bass|5th Poly Arp|Boxxx|Dramatic Opening|Gradient Whl|Rudiments),' docs/research/data/lle-silent-causes.csv) > target/arp6.csv
uv run python tools/lle_program_census.py run --work target/arp/off --images .reference/lle166 --backup "$BK" --bin target/ci/release \
  --csv docs/research/data/program-ranking.csv --only-csv target/arp6.csv --tap-only
NS4_LLE_MASTER_CLOCK=1 uv run python tools/lle_program_census.py run --work target/arp/on --images .reference/lle166 --backup "$BK" \
  --bin target/ci/release --csv docs/research/data/program-ranking.csv --only-csv target/arp6.csv --tap-only
# table (runs lle_engine_run and arp_trace, about 15 minutes on 4 cores)
uv run python tools/lle_arp_census.py --work-off target/arp/off --work-on target/arp/on --images .reference/lle166 \
  --bin target/ci/release --scratch target/arp/run --out docs/research/data/lle-arp-census.csv
# one program by hand
NS4_LLE_SYNTH_TAP=1 NS4_LLE_MASTER_CLOCK=1 target/ci/release/lle_golden --dir target/arp/on/Bank_A_Boxxx --scenario pno-key --ticks 12000 --write --pins /tmp/p.txt
```

Use a fresh work directory per feed setting: the census skips a job whose done marker exists.

**Default unchanged.** `lle_golden` built from the base commit and from this change wrote byte-identical pins for Boxxx `pno-key` with no `NS4_LLE_*` variable set. EMPIRICAL. Unit tests: `golden::master_clock::tests`, `fw::fingerprint::tests::the_master_clock_changes_the_fingerprint_only_when_on`.

## 6. The program's tempo in the golden path (OQ87, 2026-12-22)

The word is `DM(0xB016E)` of PNO core 1, written by ARM store `0xC023D7B4` ([pump-clock-writer](pump-clock-writer.md)). The recorded boot log holds it as `0x3051A1` (120 BPM). `NS4_LLE_TEMPO_BPM=<30..300>` (default unset) sends one more write of it after the boot stream.

| `idle`, 2,000 ticks, v1.66 images | `DM(0xB016E)` | Accumulator `DM(0xB0164)` |
|---|---|---|
| unset | `0x3051A1` | `0x01553C10` |
| 95 | `0x2640A0` | `0x010E2400` (0.7917 of unset; 95 / 120 = 0.7917) |

VERIFIED (run): `NS4_LLE_DM_DUMP=pno1:B0164:1,pno1:B016E:1 lle_golden --dir <images> --scenario idle --ticks 2000 --write --pins <file>`. The arp step was not measured again. The value is the caller's: `lle_golden` does not read a `.ns4p`. Decision D1121.

## Implications

- The six rows now have an LLE number, on top of the 181 of D390. The total over all 384 programs with the D395 `smp` census was not recomputed.
- Every golden-path run that depends on the program's tempo (arp, and presumably delay or LFO sync) may run at the boot log's 120 BPM. Only the arp step was measured here.
- Onset and envelope metrics of an arp program against native are not comparable unless the program's tempo is 120.

## Follow-ups

1. OQ87 answered 2026-12-22 (section 6). Re-run the arp rows with each program's tempo.
2. Trace why Rudiments posts fewer onsets than the native engine lists.
3. The read hook `SPI_WORD_READ` is a v1.66 literal; the v1.68 address was not looked up.
