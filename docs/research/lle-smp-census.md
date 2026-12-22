# LLE `smp` census config: 93 piano and 28 sample-A programs, and the 2 unexplained synth programs

- **Checked:** 2026-12-21 (`main` @ `65c67de1` plus this branch, OS v1.66, release build `cargo build --release`, 4 cores)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes, `.reference/`), OS v1.66 container (offset `0x79CB30`, fnv1a64 `5fd75f195e3671be`, checked), `target/fw_unpacked`, a golden image directory rebuilt from them (`target/golden`: ARM images, FX / ORG / PNO / SMP / SY flat SRAM, `boot_log.jsonl` from `tools/arm_bulk_tables.py capture`, base EEPROM from `arm_screens.py boot` + `arm_store.py store`, `sample.nsmp4`, `piano.npno`), `lle_golden`, `lle_engine_run`, `ns4 render-patch` and `ns4 inspect --json`. Tools: `tools/lle_smp_census.py`, `tools/lle_census_routing.py`, `tools/lle_silent_causes.py update` (all new or extended, with tests). Read: [lle-silent-programs](lle-silent-programs.md), [lle-parity-census](lle-parity-census.md), [golden-audio](golden-audio.md), [keydown-zones](keydown-zones.md), [lle-synth-voice-path](lle-synth-voice-path.md). Data: [lle-smp-census.csv](data/lle-smp-census.csv) (121 rows: program name, scenario, piano file name, status, peaks, RMS, gap; names and dB numbers only, D20, D128) and the two new columns of [lle-silent-causes.csv](data/lle-silent-causes.csv). No firmware bytes, programs, samples or audio are committed. The vendor files were read as data and never run.
- **Question:** the plain census leaves 93 piano and 28 sample-A programs silent only because it plays them on `pno-key`. Do they compare when each is played in the scenario its layers need, how far apart are LLE and native, and why do Ghost Melody and Memory Glitch stay silent with the synth tap and the master clock?

Tags follow `.agents/rules/provenance-in-code.md`: **VERIFIED** (reproduced by a command below), **EMPIRICAL** (one deterministic run), **ASSUMED**. No default and no native code changes (D22).

## 1. Short answer

1. **All 93 piano programs and all 28 sample-A programs now compare** (status `compared`: lane audible, band comparison exists), 121 of 121. No program of the two groups stays silent. EMPIRICAL (section 3, one run each, about 13 s per program).
2. **The numbers are presence and relative only.** The piano lane is the SMP bus stand-in (`SMP_BUS_TAP`, ASSUMED, `NS4_LLE_SMP_NO_BUS_TAP` turns it off) and the sample lane plays one stand-in sample for every program. Native minus LLE at the lane tap, held-window RMS: piano median +7.3 dB (quartiles +3.2 / +8.7, range -7.4 to +14.3, 19 of 93 within 3 dB), sample median -13.0 dB (range -23.6 to -2.8, 1 of 28 within 3 dB). The sample gap is the stand-in sample, not a model gap. EMPIRICAL.
3. **The routing is a rule, not a list:** `lle_census_routing.scenario_for` maps a piano layer to `smp-key`, a Sample on synth layer A (no piano) to `sy-key`, everything else to `pno-key`. 93 programs route to `smp-key` and 28 to `sy-key`, as the cause table said. VERIFIED (unit tests, and the run routes exactly the 121 rows).
4. **Ghost Melody and Memory Glitch are not silent LLE holes for their sample layer, and the cause of the missing analog layer is not found.** The earlier "silent even with `--synth-tap --master-clock`" probe never bound a sample: with `--sample` both sound at the host through SY (peak 0.028 and 0.095), and the tap adds nothing (same peak to six digits with and without it). Their analog layer is the part that never sounds: the ARM sends no key word for it and all eight voice channel records of PNO core 2 stay zero. First missing step: inside the synth key handler `0xC01EC690`, which does run for that layer. The condition inside it is open (section 5). EMPIRICAL.
5. **Cause table, 351 silent programs after this PR:** 187 `synth_tap` (opt-in `--synth-tap` only, unchanged), 121 compared in the `smp` config (93 piano, 28 sample A), 41 `sample_bc` (SY words 2 to 5 not routed, unchanged), 2 `synth` (analog layer gets no key word, sample layer A sounds in `sy-key`). So 230 of 351 stay silent in every shipped config, 121 are no longer an LLE hole. VERIFIED (`lle_silent_causes.py update` summary).

## 2. The config

`tools/lle_smp_census.py` is opt-in (a separate script; `lle_program_census.py` only gained the `smp-key` tick count and a group order entry). For each program of the cause CSV whose primary is `piano` or `scenario`:

| Step | What it does |
|---|---|
| decode | `ns4 inspect --json`, scene I layers sounding at key 60 (`lle_silent_causes.layer_kinds`) |
| route | `scenario_for(layers)`: piano layer to `smp-key` (6,000 ticks, the pinned piano lane run), Sample on synth A to `sy-key` (12,000), else `pno-key` |
| piano file | the program's layer A `.npno`, named by `Sounds: ProgramSoundRefs { piano_a: ... }` of `ns4 render-patch --backup` (the native loader's own hash lookup) and extracted from the backup to `arm/piano.npno`; deleted after the run (148 MB each, 27 distinct files for the 93 programs) |
| program | `make_program_eeprom` writes the program into the three scenario EEPROM files, as the plain census does |
| LLE | `lle_golden --scenario <s> --ticks <t> --wav`, SMP bus tap on (default for `smp-key`), volume 127 |
| native | `ns4 render-patch` note 60 velocity 100, held as long as the LLE note |
| row | `lle_program_census.row_numbers` reducer (lane chip `smp` or `sy`), plus lane peak and RMS |

Reproduction check: Astoria Grand gives native minus LLE +7.4 dB at the lane, the figure already in [lle-parity-census](lle-parity-census.md) section 3. VERIFIED.

## 3. Results

| Group | Programs | Scenario | Compared | Stay silent |
|---|---|---|---|---|
| piano (`piano` primary) | 93 (88 piano only, 5 piano plus a sample on A) | `smp-key` | 93 | 0 |
| sample A (`scenario` primary) | 28 | `sy-key` | 28 | 0 |

Lane peaks of the piano rows run -20.7 to -11.3 dBFS (median -14.0): a unity stand-in with no program level law in it, so they rank presence, not level. The sample rows sit at -4.1 dBFS in 23 of 28 (one stand-in sample), so their spread says nothing about the programs. Envelope correlation, piano: median 0.91, minimum 0.30.

Native minus LLE at note 60, the 8 largest piano files (first program by name for each, held-window RMS at the lane tap, native is the whole program with FX and master, the LLE lane is before FX):

| Program | Piano file | Native peak (dBFS) | LLE lane peak (dBFS) | Native minus LLE | Envelope corr | Worst band (LLE minus native) |
|---|---|---|---|---|---|---|
| 70s Phase Mk I | EP9 Stockholm XL 6.0 | -7.4 | -13.1 | +9.1 dB | 0.93 | high -17.2 dB |
| Concert Grand | Royal Grand 3D XL 6.1 | -11.4 | -16.4 | +10.7 dB | 0.91 | air +16.3 dB |
| CP Chorus Grand | White Grand XL 6.3 | -11.3 | -12.2 | +1.8 dB | 0.92 | high -9.2 dB |
| Felt Clouds | Felt Upright Lrg 6.2 | -6.9 | -12.9 | +6.8 dB | 0.94 | air +16.1 dB |
| Amped Phase Clav | Clavinet D6 6.1 | -15.9 | -19.4 | -2.2 dB | 0.78 | high -18.6 dB |
| Amber Upright | Amber Upright XL 6.2 | -11.0 | -12.8 | +7.8 dB | 0.92 | sub +4.2 dB |
| Logical Wurly | Wurlitzer 2 6.1 | -6.5 | -13.4 | +9.6 dB | 0.92 | high -12.9 dB |
| Rich Velvet | Velvet Grand Med 6.1 | -11.6 | -15.7 | +9.3 dB | 0.93 | high -8.2 dB |

Reading: seven of eight programs have the LLE lane 1.8 to 10.7 dB below the native render, the Clavinet 2.2 dB above. That matches the +7.4 dB of Astoria Grand and the piano level gap of [lle-parity-census](lle-parity-census.md) item 5, but the stand-in tap and the missing FX in the lane stop it from being a level claim: **this is a presence and relative result, not parity.** The high and air band gaps (about 8 to 19 dB) are the large part of the shape difference; they are in the same direction as the census rows for Astoria Grand (+16.8 dB air). EMPIRICAL.

## 4. What stays open for these two groups

- Piano level and timbre against the firmware need the real SMP mix path, not `SMP_BUS_TAP` (ns4-d83b, OQ20). The piano bound is layer A only; a program with a different piano on B plays only A's file here (17 programs have a layer B piano).
- Sample A rows need the program's own sample, not the Accordion stand-in (ns4-jejc). Until then the sample gap is a presence number.

## 5. Ghost Melody and Memory Glitch

Programs: Ghost Melody (Sample A, Sample B, Analog C, sine, octave +2, mono, voice priority 2, glide 7.7) and Memory Glitch (Sample A, Analog B with arpeggiator, legato, glide 10, octave +1). Runs: `lle_engine_run --ticks 12000 --note-on 1500:60:100 --note-off 7500:60 --keep-boot-ports --volume 127` on the census world of the program, 4 variants each.

| Run (host peak) | Ghost Melody | Memory Glitch |
|---|---|---|
| `--synth-tap` | 0 | 0 |
| `--synth-tap --master-clock` | 0 | 0 |
| `--sample` (stand-in `.nsmp4` on every Sample layer, no tap) | 0.028017 | 0.094585 |
| `--synth-tap --sample` | 0.028017 | 0.094585 |
| `--synth-tap --master-clock --sample` | 0.028017 | 0.094585 |

Per stage, Ghost Melody with `--sample`: `sy` out peak 0.592, `fx1` out 0.028 = host, `pno1` and `pno2` out 0 (Memory Glitch: `sy` 0.624, `fx1` and host 0.095). The tap added nothing on top of SY, so the analog layer never reached the host in any variant. EMPIRICAL.

**What the ARM does.** Evidence in the order it was gathered:

| Check | Result |
|---|---|
| Voice channels of PNO core 2, 8 probes `pno2:0xC1F89+0x36c:8` | 12dB Sweep (control, 2 analog layers at the key): channels 0 and 1 move from tick 1,502 (peak 1.05 and 0.93). Ghost Melody with `--sample --synth-tap`: all 8 channels zero for 12,000 ticks. Memory Glitch with `--master-clock --sample --synth-tap`: all 8 zero |
| Key words to PNO core 2, `--dump-msgs` | Sounding programs get one word per sounding layer slot at `DM(0xC1DCC + slot)` at tick 1,357 (Hybrid Str Whl: three, Space Bass and Bell Pad: two). Ghost Melody gets two (slots A and B, the sample layers) and no third word for the analog layer C at notes 36, 60 and 72. Memory Glitch gets one (slot A) and no word for slot B at notes 48 and 60, with and without `--master-clock` |
| Does the ARM reach the key handler for that layer? | `--arm-count`: the synth key handler `0xC01EC690` runs 3 times for Ghost Melody and Hybrid Str Whl and 2 times for Memory Glitch and Space Bass, the zone gate `0xC00C859C` 30 times and `0xC00C8740` 20 times in all four ([keydown-zones](keydown-zones.md) s2). So the layer is reached and the handler sends no key word for it |
| First missing step | inside `0xC01EC690` for the analog layer: no word is written to `DM(0xC1DCC + slot)` |

**Ruled out** (each by a delta run or a table over the factory programs, none is a cause proof):

| Hypothesis | Evidence against |
|---|---|
| No sample bound | binding one makes the sample layer sound but not the analog layer |
| Tap or arpeggiator clock | tap and `--master-clock` change nothing; the channel records themselves are zero |
| Octave shift out of range | note 36 (cancels +2 octaves) and 48 (cancels +1) keep the analog layer silent; both stay without the word |
| A missing message class | every address ARM sends to PNO core 2 for the sounding peers Bell Pad and Space Bass also appears for Memory Glitch (it has 4 to 16 more); the post-key difference is one missing word, not a missing address |
| A program value no other program has | against 26 factory programs with a sample and an analog layer that sound with the tap (or the master clock), every field of the two programs (non-name, non-sample-id) has a value seen in some sounding peer |
| Mono, legato or glide on the analog layer | 14 sounding programs have every non-sample layer mono or legato with glide above 0 (21 have at least one such layer); the pair is not sufficient |
| Section, scene, zone, split | key handler call counts and the global fields match sounding peers (Memory Glitch has the same section and scene masks as Bell Pad) |

**What is open:** which test inside `0xC01EC690` rejects the layer. The next step is an ARM-side trace of that function (`--arm-count` on its inner calls, a conditional-branch census on the layer object) for Ghost Melody layer C against Hybrid Str Whl layer C; the interpreter harness `tools/arm_*.py` can set the layer fields one at a time. This is recorded as OQ83 (renumber on merge) and not claimed here. The two programs are the only ones of the 189 synth programs whose analog layer is silent in every variant, so the effect is 2 programs wide.

### Correction, 2026-12-22 (OQ83)

The ARM does send the missing key word, to the other DSP. **VERIFIED (run)**: `tools/arm_dsp_capture.py one` (keys 36, 60, 84), rows at `DM(0xC1DCC..0xC1DCD)`; bits 31..29 of the word are the layer slot.

| Program | PNO core 2 | ORG (path 2, core 1) |
|---|---|---|
| Ghost Melody | slots 0, 1 (the sample layers) | slot 2 (the analog layer C), every key |
| Memory Glitch | slot 0 | slot 1 (the analog layer B), every key |
| Bell Pad, Space Bass (controls) | slots 0, 1 | none |

A code hook on `0xC01EC690..0xC01ECF90` also showed one identical instruction path for every call of the four programs, so the handler rejects no layer. The table rows above that look only at PNO core 2 ("no third word", "First missing step") are therefore wrong: the silent part is that the LLE run does not play the ORG voice. What makes the ARM place a layer on ORG, and whether the ORG core renders it in the harness, were not checked.

Reproduce:

```bash
N=target/release; W=target/ghost/Ghost_Melody          # world: tools/lle_program_census.setup_world + eeprom.bin = eeprom-organ
$N/lle_engine_run --dir $W --ticks 12000 --runs 1 --note-on 1500:60:100 --note-off 7500:60 \
  --keep-boot-ports --volume 127 --synth-tap --sample $W/arm/sample.nsmp4 \
  $(for c in 0 1 2 3 4 5 6 7; do printf -- '--probe pno2:%d:8 ' $((0xC1F89 + 0x36*c)); done) \
  --arm-count 0xC01EC690 --arm-count 0xC00C859C --dump-msgs $W/msgs     # pno2.msgs: DM(0xC1DCC..) key words
```

## 6. Reproduce the census

```bash
# images (local, never committed): OS v1.66 zip -> container at 0x79CB30 (4,037,080 bytes) -> unpack
python tools/nord_os_urls.py 1.66                                            # curl the zip, unzip with python -I
target/release/ns4 inspect container.bin --verify --unpack target/fw_unpacked
python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/dsp
for p in "0_FX FX" "1_PNO PNO" "2_ORG ORG"; do set -- $p; python tools/ns4_dsp_ldr.py target/dsp/dsp_image_$1.bin --sram target/golden/$2; done
mkdir -p target/golden/SY target/golden/SMP target/golden/arm
cp target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin target/golden/arm/
python tools/ns4_dsp_raw.py target/dsp/dsp_image_3_SY1SY2.bin --sram target/golden/SY/core1_sram.bin
python tools/ns4_dsp_raw.py target/dsp/dsp_image_4_SMP.bin --sram target/golden/SMP/core1_sram.bin
uv run --with unicorn python tools/arm_bulk_tables.py capture target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/bulk && cp target/bulk/boot_log.jsonl target/golden/   # boot_log.jsonl
uv run --with unicorn --with capstone python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
uv run --with unicorn --with capstone python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name "Studio Grand" --out target/golden/arm/eeprom.bin
# stand-in sample for sy-key: the Carina Accordion of the bank (any Sample entry works; numbers are presence only)
target/release/ns4 backup "$BK" --extract "Accordion_Harm/Carina Accordion 1_PS 4.1.nsmp4" target/golden/arm/sample.nsmp4
# run and collect (121 programs, 30 to 40 minutes with --jobs 3)
uv run python tools/lle_smp_census.py run --work W --images target/golden --backup "$BK" --bin target/release \
  --sample target/golden/arm/sample.nsmp4 --ranking docs/research/data/program-ranking.csv \
  --causes docs/research/data/lle-silent-causes.csv --only piano,scenario --jobs 3
uv run python tools/lle_smp_census.py collect --work W --ranking docs/research/data/program-ranking.csv \
  --causes docs/research/data/lle-silent-causes.csv --only piano,scenario --out docs/research/data/lle-smp-census.csv
uv run python tools/lle_silent_causes.py update --causes docs/research/data/lle-silent-causes.csv \
  --smp docs/research/data/lle-smp-census.csv --out docs/research/data/lle-silent-causes.csv
```

## Implications

- 121 of the 351 silent rows are a census routing gap, not an LLE hole; with the synth tap (opt-in `--synth-tap`, ns4-y6wg) 308 of 351 would be measurable. The remaining 43 are 41 sample B or C programs (ns4-jejc) and the 2 analog-layer programs of section 5.
- Piano and sample numbers from the `smp` config are presence and relative levels only; the SMP and synth taps are unity-gain stand-ins, not parity numbers (stand-in sample for the sample rows).
- The synth key handler skipping a layer is a new, narrow LLE question (OQ83); it does not change the synth lane work of OQ70.

## Follow-ups

1. ns4-d83b: replace `SMP_BUS_TAP` by the firmware path; re-run `lle_smp_census.py` and diff the CSV.
2. ns4-jejc: SY words 2 to 5 (sample B and C) and the program's own sample, then the 41 `sample_bc` rows.
3. OQ83: trace `0xC01EC690` for Ghost Melody layer C and Memory Glitch layer B.
4. After the opt-in synth tap lands in `lle_golden` (ns4-y6wg), fold the `tap` and `smp` configs into one census run.
