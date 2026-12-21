# The 41 `sample_bc` census programs in the LLE: what they need to sound, and what they measure

- **Checked:** 2026-12-21 (`main` @ `667382ef1` plus this branch, OS v1.66, release build `cargo +1.100.0`, `CARGO_TARGET_DIR=/home/user/tgt`, cloud container Linux x86_64)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes, `.reference/`), OS v1.66 container (offset `0x79CB30`, 4,037,080 bytes, fnv1a64 `5fd75f195e3671be` reproduced), golden image directory built as in [golden-audio](golden-audio.md) s2 and [lle4-live-audio](lle4-live-audio.md) s5 (ARM `bank0_*`, FX, ORG, PNO, SMP, SY, `eeprom.bin`, `boot_log.jsonl`, `arm/sample.nsmp4` = `Samp Lib/Accordion_Harm/Carina Accordion 1_PS 4.1.nsmp4`), `lle_golden`, `ns4 render-patch`, `tools/lle_sy_layers_census.py` (new, `tools/tests/test_lle_sy_layers_census.py`). Read: [lle-silent-programs](lle-silent-programs.md), [sample-layers-bc-lle-vs-core](sample-layers-bc-lle-vs-core.md) (#1005), [sample-sy-slots](sample-sy-slots.md), [lle-sy-layers-measured](lle-sy-layers-measured.md), [lle-synth-layer-gain-path](lle-synth-layer-gain-path.md), [lle-flash-reads](lle-flash-reads.md). Data: [lle-sy-layers-census.csv](data/lle-sy-layers-census.csv) (41 rows, program boot log) and [lle-sy-layers-census-generic.csv](data/lle-sy-layers-census-generic.csv) (41 rows, generic boot log, control). Names, statuses and dB numbers only (D20, D128). No firmware bytes, programs, samples or audio are committed; the vendor files were only read as data.
- **Question:** the 41 programs of `lle-silent-causes.csv` with `primary = sample_bc` have a Sample on layer B or C (or none on A). What does such a program need to sound in the LLE, can the golden harness play them, and how do they compare with the native render at note 60?

Tags follow `.agents/rules/provenance-in-code.md`: **VERIFIED** (reproduced by a command below), **EMPIRICAL** (one deterministic run of this harness), **ASSUMED**. A run verifies a delta, not a cause: where a cause is only plausible it says so. No default changes (D22).

## 1. Short answer

1. **All 41 programs now have a host signal and a band comparison against the native render.** With the opt-in config (`sy-key`, `NS4_LLE_SY_LAYERS=1`, the boot log captured with the program in the EEPROM) the host peak is above 0 for 41 of 41 and `compare_core_lle` returns a row for 41 of 41. EMPIRICAL (`lle-sy-layers-census.csv`).
2. **The flag moves the host for 39 of 41.** The host digest differs between flag off and flag on for 39 programs (peak +0.1 to +3.3 dB, median +0.7 dB over the 38 that sound with the flag off). Vintage Str Whl (sample on B only, no piano) is the clean case: host peak 0 (silent) with the flag off, -41.7 dBFS with it. EMPIRICAL.
3. **Two programs stay unexplained: Americana II (A+B, piano A) and J3 Split Special (B, piano A).** Host audible with the flag off and bit-identical with it on. The SY node is driven, the B sample voice is not heard at the host; no run here isolates why. Open (section 5).
4. **Three groups of the 41, by what the native side plays too:** 31 programs without a piano layer compare like for like in layers (the native render and the LLE both play only Sample layers); 10 programs have a piano layer A that the LLE run does not bind (`sy-key` has no SMP chip), so the native render is louder by the piano and the gap is not a Sample gap. EMPIRICAL.
5. **Levels are presence and relative numbers, not parity.** The LLE plays one stand-in sample (Carina Accordion) on every Sample layer; the native render plays each program's own samples. Native minus LLE held RMS over the 31 piano-free programs: median +3.0 dB, range -16.4 to +16.9 dB, 9 within 3 dB and 20 within 6 dB. A spread of that size is the sample mismatch, so none of it is a native error. EMPIRICAL.
6. **Why the generic boot log fails.** With the plain golden `boot_log.jsonl` (captured on a blank program store) the 41 runs give 37 distinct host digests (ten programs share one flag-off output, two flag-on outputs are each shared by three programs whatever their level words), and the three B-only programs are audible with the flag off. With the log captured per program the 41 digests are distinct and Vintage Str Whl is silent without the flag. So the program's own DSP words (layer level among them) reach the harness only through the boot log. VERIFIED by the `host_hash_on` and `host_hash_off` columns of the two data files (section 3).

## 2. What a program with a Sample on B or C needs to sound in the LLE

| Need | Mechanism | Tag |
|---|---|---|
| Scenario key | `sy-key` (SY chip with FX1 and FX2; PNO chips are loaded too). `pno-key` carries organ and synth voices only, so the plain census row is `lle_silent` for all 41. | VERIFIED (`lle-silent-causes.csv`: plain `lle_silent` 41 of 41, `sy` `compared`; `crates/nord-lle/src/golden/scenario.rs`) |
| Layer routing | the SY voice writes frame word `rec+0x33` = 2 x layer index, so B is words 2 and 3 and C words 4 and 5; the default SY node reads words 0 and 1 only. `NS4_LLE_SY_LAYERS=1` adds `PortRoute`s from the SY node to FX1 at `LAYER_B_FX_PORT` and `LAYER_C_FX_PORT`. `lle_golden` honours it (D350). | VERIFIED ([sample-sy-slots](sample-sy-slots.md) s5; the flag-on and flag-off host digests of 39 of 41 rows differ) |
| Sample bank | one `.nsmp4` bound to every SAMPLE-flagged layer at tick 200 (`arm/sample.nsmp4`, the stand-in of the plain `sy` config). The program's own `.nsmp4` is not served to the SY: the library flash backing reads sectors but the ARM never sends the pitch entry for it ([lle-flash-reads](lle-flash-reads.md) s3 and s4). | EMPIRICAL (same stand-in as the plain `sy` config); own sample: open |
| `.npno` / piano library | not needed for a Sample layer. A piano layer needs `smp-key`, the SMP bus tap and its own `.npno` (ns4-d83b); `sy-key` binds none, so the 10 programs with a piano layer lack it. | VERIFIED (golden scenarios; `lle-silent-causes.csv` `missing` = `sample_bc+piano` for 10 of 41) |
| Layer gain | FX1 rows 17 to 19 multiply the layer buses by `(v / 127)^2` from the ARM message `0xC011BB48`; no gain stand-in is needed in the LLE. The level word reaches the harness only through the replayed boot log, so the log must be captured with the program in the EEPROM (`tools/arm_bulk_tables.py capture --eeprom`, about 45 s per program). | VERIFIED ([lle-synth-layer-gain-path](lle-synth-layer-gain-path.md) s1 rows 1 and 5 for layer A); for B and C the effect shows here as 41 distinct digests with the program log against 37 with the generic one (EMPIRICAL) |
| Piano and organ | not loaded in `sy-key` for these programs | VERIFIED (scenario table) |

## 3. The config and the two runs

`tools/lle_sy_layers_census.py` is opt-in and separate from `lle_program_census.py`: nothing in the plain census changes (`plan`, `TICKS`, `GROUP_ORDER` are pinned by `tools/tests/test_lle_sy_layers_census.py`). It selects the rows of `lle-silent-causes.csv` with `primary = sample_bc` and runs each program twice in `sy-key`, 12,000 ticks, note 60 velocity 100: tag `sy0` (flag off) and `syl` (`NS4_LLE_SY_LAYERS=1`). The native side is `ns4 render-patch` with the same note and hold. Columns: `boot_log` (`program` or `generic`), `host_hash_on` and `host_hash_off` (host digests of the two runs), `host_peak_dbfs` and `host_peak_off_dbfs` (LLE host, flag on and off), `flag_effect` (host digest differs or not), `bc_added_rms_dbfs` (RMS of the flag-on minus flag-off host buffer, the part that the B/C routes add), native peak and RMS, `peak_native_minus_lle_db`, `rms_native_minus_lle_db`, `level_delta_host_db` (held RMS window before key-off, native minus LLE), worst band.

| Run | Boot log | Host peak above 0 | Flag moves the host | Distinct host digests |
|---|---|---|---|---|
| `lle-sy-layers-census.csv` | captured per program (`--program-boot-log`) | 41 of 41 (flag on); 40 of 41 (flag off) | 39 of 41 | 41 |
| `lle-sy-layers-census-generic.csv` | generic (`boot_log.jsonl` of the golden directory) | 41 of 41; 41 of 41 flag off | 39 of 41 | 37 |

The generic log gives the host a program independent part: ten programs share the digest `8e543ae3a2e3b685` with the flag off (`host_hash_off` of the generic CSV; six do in the per-program CSV, which is the layer A stand-in on programs whose layers are alike), and two flag-on digests are each shared by three programs. That is the layer A stand-in voice with a level that is not the program's. The per-program log removes it. EMPIRICAL.

## 4. Comparison with the native render at note 60 (8 of the 31 piano-free programs)

Native minus LLE, dB; `held` is the RMS in the window before key-off (`compare_core_lle`); peak and RMS are whole file. Layer sets cover A only, B only, A+C, A+B and A+B+C. The B/C column is the RMS of the flag-on minus flag-off host buffer in dBFS.

| Program | Sample layers | LLE host peak | LLE host RMS | Native peak | Native RMS | Peak gap | Held gap | B/C added (dBFS RMS) |
|---|---|---|---|---|---|---|---|---|
| Vintage Str Whl | B | -41.7 | -42.4 | -28.0 | -42.4 | +13.7 | +1.9 | -42.4 |
| Str Big Band II | A+C | -26.0 | -39.4 | -27.9 | -41.3 | -1.9 | +0.7 | -45.7 |
| Soft Vocal | A+B | -20.0 | -33.8 | -14.9 | -34.3 | +5.1 | +1.2 | -46.7 |
| Sweet Bells | A+B | -20.2 | -33.9 | -14.6 | -32.6 | +5.6 | +3.7 | -50.3 |
| Upright Bass | A+B | -20.3 | -35.1 | -15.6 | -32.3 | +4.7 | +4.0 | -43.5 |
| Hot Brass | A+B+C | -19.9 | -33.6 | -10.5 | -30.5 | +9.4 | +5.9 | -44.3 |
| Choral Pad | A+B+C | -25.9 | -39.7 | -34.3 | -46.7 | -8.5 | -4.6 | -45.4 |
| Heart Strings II | A+B+C | -25.6 | -39.3 | -40.9 | -53.2 | -15.3 | -13.0 | -51.1 |

How to read it: the held gap of these eight lies between -13.0 and +5.9 dB. The B/C part adds a signal 6 to 16 dB below the host RMS for the programs with a Sample on A (the stand-in on layer A dominates) and is the whole host for the B-only program. **All levels are presence only.** (1) One stand-in sample sits on every Sample layer; the native render plays each layer's own sample. (2) Only the program boot log carries the layer level; the sample voice start, velocity zones and release come from the stand-in. (3) The FX chain after FX1 is the harness one, so the host is not the hardware mix. (4) The band numbers of the CSV (worst band delta tens of dB, mostly in `air` and `high`) compare an accordion stroke with the program's samples and mean nothing about the native filter or envelope. The Vintage Str Whl row (B only, held gap +1.9 dB, whole file RMS equal) is encouraging for the B path but one stand-in and one note do not decide OQ75.

## 5. The 41 in the cause table, and why the rest stay silent

| Group | Programs | Status in this census |
|---|---|---|
| Piano-free, flag moves the host | 31 | compared (sections 1 and 4) |
| With a piano layer A, flag moves the host | 8 | compared; the LLE run has no piano, so the gap includes the piano |
| With a piano layer A, flag does not move the host (Americana II, J3 Split Special) | 2 | host audible with the flag off and on, digest identical; B/C voice not heard, cause open |
| Silent in the LLE | 0 | |

Over the 351 plain-census silent programs the three opt-in lanes now give (this PR; #1024 is merged on `main` and its `tap` config is not counted here; #1026 is still open): `sample_bc` 41, all measurable here. The other groups of [lle-silent-programs](lle-silent-programs.md) (187 `synth_tap`, 93 `piano`, 28 `scenario`) are the subject of #1024 and #1026 and are not counted by this PR; if both land, 351 - 41 - 187 - 93 - 28 = 2 programs (Ghost Melody, Memory Glitch) stay silent in every config. `lle_program_census.py` itself still reports 351 silent in the plain configuration.

What stays unverified for the 41: (a) the program's own sample (the stand-in is used); (b) the piano layer of the 10 piano programs; (c) the two unchanged programs; (d) the flag-off host of Soul Bass Split and J3 Split Special (B-only samples with a piano A) is audible with no B route, which this run cannot explain (`lle_golden sy-key` has no key-less control, `--notes` rejects an empty list); (e) the hardware: nothing here is compared with a recording.

## 6. Reproduce

```bash
export CARGO_TARGET_DIR=/home/user/tgt
cargo +1.100.0 build --release -p nord-tools --bin lle_golden --bin lle_engine_run -p nord-core --bin ns4
N=$CARGO_TARGET_DIR/release
BK=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
# golden directory D: see golden-audio.md s2 and lle4-live-audio.md s5; D/arm/sample.nsmp4 from
$N/ns4 backup "$BK" --extract "Samp Lib/Accordion_Harm/Carina Accordion 1_PS 4.1.nsmp4" D/arm/sample.nsmp4
# control: generic boot log (about 10 minutes, 4 jobs)
uv run python tools/lle_sy_layers_census.py run --work WG --images D --backup "$BK" --bin $N \
  --sample D/arm/sample.nsmp4 --ranking docs/research/data/program-ranking.csv \
  --causes docs/research/data/lle-silent-causes.csv --jobs 4
uv run python tools/lle_sy_layers_census.py collect --work WG --ranking docs/research/data/program-ranking.csv \
  --causes docs/research/data/lle-silent-causes.csv --out docs/research/data/lle-sy-layers-census-generic.csv
# main run: boot log captured with each program (about 20 minutes, 4 jobs)
uv run --with unicorn --with capstone python tools/lle_sy_layers_census.py run --work WP --images D \
  --backup "$BK" --bin $N --sample D/arm/sample.nsmp4 --ranking docs/research/data/program-ranking.csv \
  --causes docs/research/data/lle-silent-causes.csv --jobs 4 --program-boot-log
uv run python tools/lle_sy_layers_census.py collect --work WP --ranking docs/research/data/program-ranking.csv \
  --causes docs/research/data/lle-silent-causes.csv --out docs/research/data/lle-sy-layers-census.csv
```

## Implications

- The 41 `sample_bc` rows are no longer an LLE hole: they have a host signal and a comparison with the native render, behind an opt-in flag. The plain census is unchanged.
- The program boot log is part of the measurement. A census of Sample, piano or synth programs that replays the generic boot log hides the program's level words; the per-program capture should be the default of any new opt-in config (`--program-boot-log`).
- No native change and no OQ75 answer: the native B/C error against the program's own sample is still unmeasured. What this adds to OQ75 is that the LLE path for B and C is measurable with the stand-in and that the flag effect is small next to a layer A voice (median +0.7 dB at the peak).
- The retag of the #1005 note rows without a reproducible check is done: five rows moved from "VERIFIED (code read)" to ASSUMED or cite a test or a `grep`.

## Follow-ups

1. Americana II and J3 Split Special: trace which SY slot the voice writes (`tools/sy_slot_census.py`, `sharc-live --sy-slots 3`) and why the host does not change; Soul Bass Split and J3 flag-off audio.
2. Own samples: bind each program's `.nsmp4` per layer (ns4-jejc criterion 3, OQ75 step) and repeat the eight rows; then the held gap of the piano-free programs becomes a native-minus-LLE level with a meaning.
3. Piano layer for the 10 programs: `smp-key` with the program's `.npno` in the same run as the Sample layers (ns4-d83b).
4. A key-less `sy-key` control in `lle_golden` (the flag-off audio of the B-only programs with a piano A).
