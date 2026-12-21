# LLE-silent programs: per-program causes for the 351 silent census rows

- **Checked:** 2026-12-21 (`main` @ `ee3cc3dc1` plus this branch, OS v1.66, release build `cargo +1.100.0`, `CARGO_TARGET_DIR=target/ci1100`)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes, in `.reference/`), the v1.66 golden image directory (`lledir6`: ARM `bank0_CODE.bin` / `bank0_SRAM.bin`, FX, ORG, PNO, SMP, SY, `boot_log.jsonl`, `sample.nsmp4`), `lle_golden`, `lle_engine_run`, `ns4 inspect --json`, `tools/lle_program_census.py` (#1003), `tools/program_expect.py`, `tools/lle_silent_causes.py` (new, `tools/tests/test_lle_silent_causes.py`). Read: [lle-program-census-384](lle-program-census-384.md), [lle-parity-census](lle-parity-census.md), [lle-boot-recall-ports](lle-boot-recall-ports.md), [lle-synth-voice-path](lle-synth-voice-path.md), [lle-sy-layers-measured](lle-sy-layers-measured.md). Data: [lle-silent-causes.csv](data/lle-silent-causes.csv) (384 rows: program name, layer kinds, statuses, probe peaks, missing lanes; numbers and names only, D20, D128). No firmware bytes, programs, samples or audio are committed. The vendor files were only read as data, never run.
- **Question:** the census marks 351 of 384 programs silent in the plain LLE configuration. For each one, which layers sound at the test key, which lane has no audible path in the LLE, which gate is missing, and what is the smallest LLE-side option that makes the largest group audible?

Tags follow `.agents/rules/provenance-in-code.md`: **VERIFIED** (reproduced by a command below), **EMPIRICAL** (one deterministic run of this harness), **ASSUMED**. No default is changed (D22).

## 1. Short answer

1. **The census reproduces exactly.** Re-run of all 384 programs (535 rows, 14 jobs, about 45 minutes): plain 33 compared / 351 silent, `route` 27 / 11, `sy` 97 / 16. All 535 statuses equal the committed [lle-program-census.csv](data/lle-program-census.csv); 35 numeric cells moved by at most 6.9 dB or changed worst band, from native-side changes on `main` since #1003. VERIFIED (section 5).
2. **No program is silent because the test key misses it.** At note 60 every one of the 384 programs has at least one scene I layer with zone gain and level above 0 (`program_expect.expect`). The silence is the LLE, not the test event. VERIFIED.
3. **187 of the 351 silent programs (53%) become audible with the synth tap, which `lle_golden` lacks.** Some of them also lack another lane (see section 2). With the existing opt-in `lle_engine_run --synth-tap --keep-boot-ports` (same program, note 60 velocity 100, 12,000 ticks) 181 of 189 synth-layer programs have a host peak above 0 (0.0028 to 0.57, median 0.024, full scale 1.0; a unity-gain stand-in, not parity numbers), and 6 more sound when the Master Clock feed `--master-clock` is added (arpeggiator programs). Only 2 stay silent: Ghost Melody and Memory Glitch. EMPIRICAL (section 3).
4. **The rest is three different gates, none of them the synth lane:** 93 programs whose first missing lane is the piano (`smp-key`, SMP bus tap, own `.npno`), 41 with a sample layer on B or C (or no sample on A) that the golden SY routes do not carry, 28 that are only on the wrong scenario (a layer A sample plays in `sy-key` with the stand-in sample, never in `pno-key`). EMPIRICAL (section 2).
5. **Owner of the largest group:** an opt-in `NS4_LLE_SYNTH_TAP` in `lle_golden` (the plumbing `set_synth_voice_tap` and `return_feed::set_synth_voice_tap` exist), plus a `tap` config in `tools/lle_program_census.py`. That belongs to the LLE synth session (bean ns4-y6wg, OQ70), not to this PR. The tap is a stand-in (unity gain, 2:1 decimation, ASSUMED in `audio_bus_voice.rs`), so the new rows would rank gaps, not prove parity.

## 2. Cause table (351 silent programs)

One row per program in [lle-silent-causes.csv](data/lle-silent-causes.csv) (`primary` is the first of synth, synth_tap, sample, sample_bc, piano, organ in the `missing` list; `layers` lists the scene I layers that sound at key 60 with their kind). Counts below are programs by `primary`; the last column counts every program that lacks the lane at all, including programs whose primary is another lane.

| Primary cause (`primary`) | Programs | Layer kinds | Gate or lane missing | Programs missing the lane at all |
|---|---|---|---|---|
| `synth_tap` | 187 | synth layers Analog, FM and Wavetable (126 synth only, 41 with piano, 7 with sample B or C, 7 with a sample on A that `sy-key` does not play, 4 and 2 with sample and piano) | the voice ends in the channel record `DM(0xC1F89 + 0x36 c)` of PNO core 2; `lle_golden` never adds it to a lane. `lle_engine_run --synth-tap` does and the host sounds | 187 |
| `piano` | 93 | 88 piano only, 5 piano plus sample | `smp-key` not run: needs the SMP bus tap stand-in, the SMP pace and the program's own 148 MB `.npno` (ns4-d83b) | 150 (with 57 programs whose primary is synth, sample or sample_bc) |
| `sample_bc` | 41 | Sample on B or C, or no Sample on A | golden `sy-key` carries words 0 and 1 (layer A) only; SY words 2 to 5 are not routed to FX1 (ns4-jejc, [sy-slot-census](sample-sy-slots.md)) | 51 |
| `scenario` | 28 | one Sample layer A | `pno-key` is the wrong lane for a sample layer: it is audible in `sy-key` with the Accordion stand-in (compared, not a parity claim) | 0 |
| `synth` | 2 | Ghost Melody (Sample A and B, Analog C), Memory Glitch (Sample A, Analog B, arp) | silent even with `--synth-tap --master-clock`; first missing step unknown, needs a `--probe` of `DM(0xC1F89..)` | 2 |
| `sample` (lane only) | 0 as primary, 11 as a lane | Sample layers | `sy-key` itself silent (16 rows over all programs, 11 of them in this list); each has a synth or piano lane ranked above it; the SY cause is not isolated here | 11 |

Total 187 + 93 + 41 + 28 + 2 = 351. VERIFIED (`tools/lle_silent_causes.py classify`, the `summarize` JSON). The 33 programs that sound in plain also lack lanes for their non-organ layers (3 synth, 1 synth + sample + piano, 1 synth + piano, 1 synth + sample): the organ lane is compared, the rest of the program is not.

Not a cause, ruled out per program: key outside the split zone, layer level 0, no scene I layer (all 384 programs sound at note 60), arpeggiator delay (OQ40: the 30 arp programs among the 187 sound within the 12,000 tick hold; 6 needed the Master Clock feed).

## 3. Largest group: what makes the synth programs audible

Probe per silent program with a non-Sample synth layer (189 programs), `lle_engine_run` on the census world of the program (the same program EEPROM the census wrote):

```text
lle_engine_run --dir WORLD --ticks 12000 --runs 1 --note-on 1500:60:100 --note-off 7500:60 \
  --keep-boot-ports --volume 127 --synth-tap --wav WORLD/probe_synth_tap.wav     # then + --master-clock
```

| Run | Programs | Host peak above 0 | Notes |
|---|---|---|---|
| plain, no tap (golden digest of the census) | 189 | 0 | host `silent`, `pno2` gets 19,423 posts incl. the key words (12dB Sweep, as Smooth Lead in [lle-parity-census](lle-parity-census.md) s5) |
| `--synth-tap` | 189 | 181 (peak 0.0028 to 0.57, median 0.024) | 8 silent: Boxxx, Gradient Whl, 16th Note Bass, Dramatic Opening, 5th Poly Arp, Rudiments (arp on) and Ghost Melody, Memory Glitch |
| `--synth-tap --master-clock` on those 8 | 8 | 6 (0.0011 to 0.044) | Ghost Melody and Memory Glitch stay 0 |

Worked example: 12dB Sweep, no tap host peak 0.0, with `--synth-tap --keep-boot-ports` 0.0674; with the golden `boot_log.jsonl` and `--synth-tap` 0.0411. EMPIRICAL. The peaks are not level claims: the tap has unity gain and no layer gain, pan or mix (ASSUMED, `audio_bus_voice.rs`).

**Smallest fix, not applied here.** Add `NS4_LLE_SYNTH_TAP=1` (strict parse like `NS4_LLE_BOOT_PORTS`) to `crates/nord-lle/src/golden/fw.rs`, call `set_synth_voice_tap(&["pno2", "org2"])` after the world is built, add `b"synth_tap"` to `fingerprint_with_flags` so default pins stay bit identical, and give `tools/lle_program_census.py` a `tap` config for programs with a non-Sample synth layer. A unit test pins that the default digest is unchanged and the flag moves the host. This is the same tap `lle_engine_run` already uses; it needs no new firmware knowledge. Owner: the LLE synth session (ns4-y6wg, OQ70). It does not answer OQ70: what the firmware itself uses to carry the voice to a lane is still unknown, the tap replaces it.

## 4. What this changes for the census

- **Synth** (263 programs with a synth layer) is no longer "no comparison possible": the existing tap is enough to run native versus LLE for 187 of the 189 silent synth programs, as long as the tap is labelled a stand-in.
- The 28 `scenario` rows are already compared in `sy` (stand-in sample); they are not LLE holes.
- Piano (93 + 57) and sample B/C (51) need the beans ns4-d83b and ns4-jejc; the table gives their exact program lists.
- The headline "351 silent" over-states the LLE gap: 187 become audible with the harness tap, 28 a wrong scenario, 41 a SY routing, 93 piano, 2 `synth` (silent even with the tap).

## 5. Reproduce

```bash
export CARGO_TARGET_DIR=target/ci1100
cargo +1.100.0 build --release -p nord-tools --bin lle_golden --bin lle_engine_run -p nord-core --bin ns4
N=$CARGO_TARGET_DIR/release
BK=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
# 1. census (images: golden directory, never committed; ~50 min with --jobs 14)
uv run python tools/lle_program_census.py run --work W --images lledir6 --backup "$BK" --bin $N \
  --sample lledir6/arm/sample.nsmp4 --csv docs/research/data/program-ranking.csv --jobs 14
uv run python tools/lle_program_census.py collect --work W --csv docs/research/data/program-ranking.csv --out W/census.csv
# 2. synth-tap probe on the silent programs with a non-Sample synth layer, then the Master Clock retest
uv run python tools/lle_silent_causes.py probe --census W/census.csv --work W --programs W/progs \
  --ns4 $N/ns4 --lle-engine-run $N/lle_engine_run --out W/probe.csv --jobs 16
uv run python tools/lle_silent_causes.py probe --census W/census.csv --work W --programs W/progs \
  --ns4 $N/ns4 --lle-engine-run $N/lle_engine_run --out W/probe_mc.csv --jobs 8 --master-clock --retest W/probe.csv
# 3. the table
uv run python tools/lle_silent_causes.py classify --census W/census.csv --programs W/progs \
  --probe W/probe.csv --probe-mc W/probe_mc.csv --out docs/research/data/lle-silent-causes.csv --ns4 $N/ns4
# 4. classify leaves the `smp` and `after` columns blank: restore them from the smp census (section 6)
uv run python tools/lle_silent_causes.py update --causes docs/research/data/lle-silent-causes.csv \
  --smp docs/research/data/lle-smp-census.csv --out docs/research/data/lle-silent-causes.csv
```

## 6. Update (opt-in `smp` config, D395)

[lle-smp-census](lle-smp-census.md) runs the two groups that only needed another scenario. Counts of the 351 silent programs now (`tools/lle_silent_causes.py update`, columns `smp` and `after` of [lle-silent-causes.csv](data/lle-silent-causes.csv)):

| After | Programs | Why |
|---|---|---|
| compared in the `smp` config (`compared_smp`) | 121 (93 piano, 28 sample A) | `smp-key` with the program's `.npno` and the SMP tap stand-in, or `sy-key` with the stand-in sample; presence and relative numbers only |
| `synth_tap` | 187 | audible only with the opt-in `--synth-tap` (ns4-y6wg) |
| `sample_bc` | 41 | SY words 2 to 5 not routed (ns4-jejc) |
| `synth` | 2 | Ghost Melody, Memory Glitch: the earlier probe bound no sample; with one, the sample layer A sounds through SY and the analog layer gets no key word (OQ83) |

230 stay silent in the shipped configs, 121 are no longer an LLE hole. The "2 unexplained" row of section 2 is corrected: they are not silent for lack of the tap or the clock.

## 7. Update: the 41 `sample_bc` programs (D400)

Opt-in `tools/lle_sy_layers_census.py` (`sy-key`, `NS4_LLE_SY_LAYERS=1`, boot log captured per program) plays all 41 rows with `primary = sample_bc`: 41 of 41 have a host signal and a comparison with the native render at note 60; the flag moves the host for 39 (Americana II and J3 Split Special do not, cause open). Stand-in sample on every Sample layer, no piano: presence only ([lle-sy-layers-census](lle-sy-layers-census.md), [data](data/lle-sy-layers-census.csv)). EMPIRICAL.

Of the 351 plain-census silent programs, with sections 6 and 7 (the 121 of D395 and these 41) 351 - 121 - 41 = 189 stay silent in the shipped configs: 187 `synth_tap` (audible only with the opt-in tap config of #1024) and 2 `synth` (Ghost Melody, Memory Glitch). The plain `lle_program_census.py` still reports 351. The 41 are not parity: one stand-in sample for every layer, no piano, the harness FX chain, no hardware recording.


## Implications

- The plain census over-counts LLE holes. Wiring the synth tap into the golden harness converts 187 silent rows into rows with a number, the single biggest change available to the census; no firmware change is needed.
- Piano and sample B/C are still real LLE gaps (93 + 41 primary programs); they need their own beans, not a flag.
- Do not read the tap peaks as parity: layer gain, pan and mix are not in the tap (ASSUMED).

## Follow-ups

1. ns4-y6wg: opt-in `NS4_LLE_SYNTH_TAP` in `lle_golden` and a `tap` census config (section 3), then native versus LLE for the 187 rows. Done in D390: [lle-synth-tap-census](lle-synth-tap-census.md) (181 of 187 compare, 6 arp programs need the Master Clock feed).
2. Ghost Melody and Memory Glitch: done in [lle-smp-census](lle-smp-census.md) s5 (no key word for the analog layer; cause open, OQ83).
3. ns4-jejc and ns4-d83b own the 41 sample B/C and 93 piano rows; re-run `tools/lle_silent_causes.py` after each lands.
4. After the synth tap lands, re-run the three steps of section 5 and diff `lle-silent-causes.csv`.
