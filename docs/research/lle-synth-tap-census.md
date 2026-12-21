# LLE synth-tap census: the 187 "synth tap missing" programs, measured

- **Checked:** 2026-12-21 (`main` @ `65c67de` plus this branch, OS v1.66, release build of the repo toolchain, `CARGO_TARGET_DIR=target/ci`)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes, in `.reference/`), OS update v1.66 (container at `0x79CB30`, 4,037,080 bytes, fnv1a64 `5fd75f195e3671be` reproduced), golden image directory `.reference/lle166` built by the recipe of [organ-level-firmware-oracle](organ-level-firmware-oracle.md) s1 (DSP images, ARM boot state, base EEPROM, `boot_log.jsonl`), `lle_golden`, `ns4 render-patch`, `tools/lle_program_census.py` (new `tap` config), `tools/lle_synth_tap_census.py` (new). Read: [lle-silent-programs](lle-silent-programs.md), [lle-synth-voice-path](lle-synth-voice-path.md), [lle-synth-layer-gain-path](lle-synth-layer-gain-path.md). Data: [lle-synth-tap-census.csv](data/lle-synth-tap-census.csv) (187 rows) and [lle-synth-tap-ranking.csv](data/lle-synth-tap-ranking.csv) (187 rows, the census columns); names, statuses and levels only, D20, D128. The vendor files were only read as data, never run.
- **Question:** `lle_golden` has no synth tap, so 187 of the 351 silent census programs have no LLE number. With an opt-in tap in the golden path, how many are audible, how loud against the native render at note 60, and why do the rest stay silent?

Tags follow `.agents/rules/provenance-in-code.md`. No default is changed (D22).

## 1. Short answer

1. **`NS4_LLE_SYNTH_TAP=1` (default off) adds the tap to `lle_golden`.** Same stand-in as `lle_engine_run --synth-tap`: the moved voice channel records `DM(0xC1F89 + 0x36 c)` of `pno2` and `org2` are added to their output frames. A unit test on a synthetic world fails without the wiring (host peak 0 with and without) and passes with it; the fingerprint gets one extra part only when the flag is set. VERIFIED by `golden::synth_tap::tests` and `fw::fingerprint::tests::the_synth_tap_changes_the_fingerprint_only_when_on`.
2. **181 of the 187 programs now compare (97%); 6 stay silent.** The six are the arpeggiator programs 16th Note Bass, 5th Poly Arp, Boxxx, Dramatic Opening, Gradient Whl and Rudiments. They need the Master Clock feed, which `lle_golden` does not have (`lle_engine_run --master-clock` makes them sound). This is the same split `lle_engine_run` gave in [lle-silent-programs](lle-silent-programs.md) s3 (181 audible, the same arp programs silent). EMPIRICAL.
3. **The census now has a number for 214 of 384 programs** (33 plain + 181 tap), up from 33. The remaining 170 silent rows are piano 93, sample layer B or C 41, wrong scenario 28, `synth` (Ghost Melody, Memory Glitch) 2, arpeggiator 6.
4. **The tap levels are not parity numbers and not even a program ranking.** LLE lane held RMS minus native held RMS has median +14.2 dB, 5th to 95th percentile -5.9 to +32.5 dB (180 programs with a usable held-window RMS; recomputed from `lle-synth-tap-census.csv` with `numpy.percentile(..., method="linear")`, the default; the rounded CSV gives -5.86 and +32.51, `higher` would give -5.7 and +34.7), and the Spearman rank correlation between the LLE lane RMS and the native RMS over those 180 programs is **0.11** (average ranks for ties, from the rounded CSV columns `lle_lane_rms_dbfs` and `native_rms_dbfs`: 0.115): the unity-gain tap carries no layer level, velocity or amp-envelope gain, so even the order of programs by level is not meaningful. Shape metrics (onset, envelope correlation, decay, band shape) are the use of these rows until the real synth gain path is modelled (OQ70, ns4-y6wg). ASSUMED mix, EMPIRICAL measurement.
5. **Default digests are unchanged.** Control run on 12dB Sweep with no environment variable: host and `pno2` `silent hash=98a3ed122d14eda5` (the all-zero stream), `pno2 posts=19423`, the same as the plain census; with the tap `pno2` is driven (peak `3f0dd39a`). EMPIRICAL.

## 2. Method

```text
NS4_LLE_SYNTH_TAP=1 lle_golden --dir WORLD --scenario pno-key --ticks 12000 --wav WORLD/wav_tap
```

`WORLD` is the census world of the program (program EEPROM from `tools/make_program_eeprom.py`, boot log replay as the plain census). Note 60, velocity 100, on at tick 1,500, off at tick 7,500 (24,000 ticks = 1 s). The lane is `pno2` (the tone chip that carries the voice records), the host is the FX1 output. Native: `ns4 render-patch` default render, note 60, velocity 100, held for the same 12,000 ticks. Level = peak and held-window RMS (0.0875 to 0.2375 s after the first sound, as `tools/organ_level_census.py`), dBFS. `lane_minus_native_db` = LLE lane held RMS minus native held RMS (positive: the LLE lane is louder).

Selection: the 187 rows with `primary = synth_tap` of [lle-silent-causes.csv](data/lle-silent-causes.csv) (`--only-csv ... --only-primary synth_tap`). The census engine label `sample` also covers programs that mix a Sample layer with Analog, FM or Wavetable layers (27 of the 187), so the tap job runs for `synth` and `sample` labels.

## 3. Result per layer kind (181 audible)

| Synth layer kinds | Programs |
|---|---|
| Analog | 128 |
| Analog + Sample | 23 |
| Analog + FM | 11 |
| FM | 7 |
| Wavetable | 4 |
| Analog + Wavetable | 4 |
| FM + Sample | 2 |
| FM + Sample + Wavetable | 1 |
| Analog + FM + Wavetable | 1 |

Per-program rows: [lle-synth-tap-census.csv](data/lle-synth-tap-census.csv) (levels) and [lle-synth-tap-ranking.csv](data/lle-synth-tap-ranking.csv) (worst band, shape error, onset, decay, envelope correlation). Over the 181: envelope correlation median 0.5 (10th to 90th percentile -0.2 to 0.9), shape error median 16.2 dB, onset delta median -0.5 ms (the tap starts with the key, as the native render does). The held window of ScissorSplit Whl is silent at the lane (the voice is later than the window; `to_db` would floor it to -180 dBFS), so its row keeps the peak, has no RMS gap and status `audible_no_rms`: 180 rows are `compared` and 1 is `audible_no_rms`.

**Golden boot log versus `--keep-boot-ports`.** The golden world replays the captured boot log; `lle_engine_run --keep-boot-ports` captures the real recall. Host peak golden minus the `lle_engine_run` probe peak of [lle-silent-causes.csv](data/lle-silent-causes.csv) over the 181: median +1.2 dB, 5th to 95th percentile -12.4 to +12.1 dB, 47 within 1 dB. Both runs make the same 181 programs audible; their levels are not the same run, so compare golden to golden.

## 4. Native versus LLE tap at note 60 (8 programs)

Rule (no cherry picking): the first six single-layer Analog programs by name, plus the only single-layer Wavetable and the only single-layer FM program of the 181. Peak and RMS in dBFS.

| Program | Kind | LLE lane peak | LLE lane RMS | Native peak | Native RMS | Lane minus native RMS (dB) | Lane minus native peak (dB) | Host minus native RMS (dB) |
|---|---|---|---|---|---|---|---|---|
| 80s Sci-Fi | Analog | -11.0 | -17.7 | -19.4 | -35.3 | +17.5 | +8.4 | -3.0 |
| Allround Lead | Analog | -15.0 | -15.7 | -14.0 | -20.8 | +5.1 | -1.0 | -17.7 |
| Analog PWM | Analog | -9.8 | -11.5 | -19.2 | -25.1 | +13.6 | +9.4 | -6.5 |
| Andromeda | Analog | -9.2 | -18.5 | -22.7 | -36.0 | +17.5 | +13.5 | -6.2 |
| Big White Scape | Analog | -12.1 | -16.8 | -22.0 | -27.3 | +10.5 | +9.9 | -6.4 |
| Burning Lead | Analog | -15.0 | -15.7 | -11.9 | -15.7 | 0.0 | -3.1 | -29.1 |
| Dreamy Syn Tines | Wavetable | +3.7 | -0.5 | -12.0 | -20.6 | +20.0 | +15.7 | +3.6 |
| Synth Clarinet | FM | -12.0 | -15.0 | -11.7 | -16.4 | +1.4 | -0.3 | -15.0 |

**Caveat, read before using any number here.** The tap has unity gain and sits before the layer gain, the FX1 `(v/127)^2` stage and the master ([lle-synth-layer-gain-path](lle-synth-layer-gain-path.md)); its 2:1 decimation is a plain pair average (ASSUMED, `audio_bus_voice.rs`). The gap spans 0.0 to +20.0 dB on these eight and +5 to +20 dB for most of the 181, so the LLE lane is usually the louder one and the spread says the missing gain is program dependent. The host columns include FX1 and sit from 29 dB under to 4 dB over the native level on these eight (mostly under), for the same reason. Only shape (onset, envelope, band shape, decay) can be read against the native render until the synth gain path is modelled. The peak and RMS gaps of one program differ by up to 9 dB (Andromeda +13.5 peak, +17.5 RMS), which also shows that the tap's crest factor is not the native one.

## 5. Cause table update (351 silent programs)

| Primary cause | Before (351 silent) | Now compared or still silent |
|---|---|---|
| `synth_tap` | 187 | 181 compare with the tap; 6 silent (arpeggiator, no Master Clock feed in `lle_golden`) |
| `piano` | 93 | unchanged (ns4-d83b) |
| `sample_bc` | 41 | unchanged (ns4-jejc) |
| `scenario` | 28 | unchanged (compared in `sy`, stand-in sample) |
| `synth` | 2 | unchanged (Ghost Melody, Memory Glitch: silent with tap and Master Clock in `lle_engine_run` too) |
| Total silent | 351 | 170 |

## 6. Reproduce

```bash
export CARGO_TARGET_DIR=target/ci
cargo build --release -p nord-tools --bin lle_golden --bin lle_engine_run -p nord-core --bin ns4
N=$CARGO_TARGET_DIR/release
BK=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
# images: recipe of organ-level-firmware-oracle.md s1 (also ns4_dsp_raw.py for SY and SMP,
# a52-end-to-end.md s2) into .reference/lle166, boot_log.jsonl also at its root
uv run python tools/lle_program_census.py run --work W --images .reference/lle166 --backup "$BK" --bin $N \
  --csv docs/research/data/program-ranking.csv --only-csv docs/research/data/lle-silent-causes.csv \
  --only-primary synth_tap --tap-only --jobs 4          # about 18 minutes on 4 cores
uv run python tools/lle_synth_tap_census.py --work W --causes docs/research/data/lle-silent-causes.csv \
  --out docs/research/data/lle-synth-tap-census.csv
uv run python tools/lle_program_census.py collect --work W --csv docs/research/data/program-ranking.csv \
  --only-csv docs/research/data/lle-silent-causes.csv --tap-only --out docs/research/data/lle-synth-tap-ranking.csv
# one program by hand
NS4_LLE_SYNTH_TAP=1 $N/lle_golden --dir W/Bank_A_12dB_Sweep --scenario pno-key --ticks 12000 --pins /tmp/p.txt --write --wav /tmp/w
```

## Implications

- 181 more census rows carry a native-versus-LLE number; shape metrics are usable, levels are not.
- The level gap cannot be closed by a constant: it is program dependent (Spearman 0.11), so the real gain path (layer level, velocity, amp envelope, FX1, master) has to be found in the firmware (OQ70) before any synth level claim.
- `lle_golden` needs a Master Clock feed to cover the six arpeggiator programs.

## Follow-ups

1. ns4-y6wg: model the synth gain path (what multiplies the voice record before FX1), then re-run this census and read the gap per program.
2. Port the `--master-clock` feed (`return_feed::Feed::master_clock`) to `lle_golden` as an opt-in so the six arp programs compare. Done in D445: [lle-arp-census](lle-arp-census.md).
3. Ghost Melody and Memory Glitch: probe `DM(0xC1F89..)` (unchanged from lle-silent-programs).
