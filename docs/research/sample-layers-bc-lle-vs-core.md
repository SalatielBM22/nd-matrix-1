# Sample voice on layers B and C: native core against the LLE (repo evidence only)

- **Checked:** 2026-12-21
- **Sources:** code read in `crates/nord-core` (`engine/mix.rs`, `engine/midi_dispatch.rs`, `engine/preset_load.rs`, `engine/output_routing.rs`, `synth/mod.rs`, `synth_sample.rs`, `cbin/backup.rs`); committed notes [sample-sy-slots](sample-sy-slots.md) (data `data/sample-sy-slots.csv`), [lle-sy-layers-measured](lle-sy-layers-measured.md), [synth-layer-gain-native-vs-lle](synth-layer-gain-native-vs-lle.md), [synth-layer-level-law](synth-layer-level-law.md), [synth-e2e-oracle-vs-native](synth-e2e-oracle-vs-native.md), [lle-synth-voice-path](lle-synth-voice-path.md). Cloud session: no firmware, no `.reference/`, no factory bank, no `lle_engine_run`, no `lle_golden`. Per-sample presets (PR 977) and the FX1 gain path note (PR 982, `lle-synth-layer-gain-path.md`) were still open PRs when this was written and are not covered here; the layer law `(v/127)^2` is already in `main` code.
- **Question:** Where can the native Sample voice on layer B or C differ from layer A, what in the repo says the LLE differs, and what can be pinned without firmware?

Tags per `.agents/rules/provenance-in-code.md`: **VERIFIED** reproduced by a named test or command, **EMPIRICAL** measured in a recorded run, **ASSUMED** reading.

## 1. Native path: one voice type, one law

| Point | Native behaviour for A / B / C | Tag |
|---|---|---|
| Voice type, allocation | `synth_a`, `synth_b`, `synth_c` are three `SynthLayer::new(fs)` (`engine/mod.rs`); each owns its voices. No shared pool, so no cross-layer stealing. | ASSUMED (code read; no test pins the absence of stealing between layers; confirm with a test that fills layer A's voices while layer B plays) |
| Note routing | `layer_note_on` / `layer_note_off` call the same `note_on_with_gain` / `note_off` per layer (`engine/midi_dispatch.rs`). | VERIFIED at the render (`sample_on_layer_b_and_c_renders_bit_identical_to_layer_a`: same note, same sample, bit-identical audio on A, B, C); the code structure itself is a code read |
| Sample load | `load_synth_nsmp4_bytes(0..=2)` and `resolve_program_sounds` treat the three layers alike (`engine/program.rs`, `cbin/backup.rs`). | ASSUMED (code read; the test binds the sample by hand, not through `resolve_program_sounds`; confirm with a backup-resolving test on a B-only program) |
| Program params | `apply_synth_layer(layer, ..)` fills the same fields from `layer_a/b/c`; cutoff morph and `synth_morph` are per-layer arrays (`engine/preset_load.rs`). | ASSUMED (code read; no test loads a program with different words on B and C; confirm with one) |
| Sample start, loop, velocity zones, release, filter and envelope words | all inside `SynthLayer`, no layer index is read. | VERIFIED for the symbol (`grep -rn LayerId crates/nord-core/src/synth crates/nord-core/src/synth_sample.rs` prints nothing at this commit); "no other layer dependence" is ASSUMED |
| Layer gain | `engine/mix.rs`: `_ => layer_gain(level, synth_layer_law)` for indices 4, 5, 6, i.e. `(v/127)^2` by default (D343). | VERIFIED (`layer_gain_matches_the_lle_fx1_ratios`, `sample_layer_gain_follows_the_squared_fader_on_every_layer`) |
| Per-layer FX1 rack | `fx_chains[i]` and `layer_levels[i]` are per layer but start equal; the render is bit-identical across A/B/C with default racks. | VERIFIED (`sample_on_layer_b_and_c_renders_bit_identical_to_layer_a`) |
| Output routing | `LAYER_SOURCE = [0,0,2,3,4,5,6]`: each synth layer is its own source; defaults send all three to Main. | VERIFIED (same test, Main L/R) |
| Pan | none on any synth layer (firmware has none, PR 982 finding 3). | VERIFIED for layer A (`synth_layer_level_has_no_pan`); ASSUMED for B and C (no test) |
| Boot recall | no layer-specific recall path in native. | ASSUMED (code read, no test; confirm with a recall test of a B-only sample program) |

Conclusion: the native core cannot differ between A, B and C for the same sample, program words and level, apart from data that differs per layer by design (the program's own words, the rack, the level).

## 2. LLE side: where B and C do differ

| Fact | Tag |
|---|---|
| The ARM gives the SY voice frame word `rec+0x33` = 2 x layer index (A 0, B 2, C 4); the default SY tap reads words 0 and 1 only, so six of seven programs with no sample on A are digitally silent there. | EMPIRICAL, [sample-sy-slots](sample-sy-slots.md) s1 (`data/sample-sy-slots.csv`: 7 programs, peak 0.05394 per voice with the `slots` tap) |
| 111 of 384 programs have an enabled sample layer in scene I; 97 on A, 14 with none on A; 53 of the 97 also have one on B or C. | EMPIRICAL, `tools/sy_slot_census.py` run recorded in the same note |
| With `NS4_LLE_SY_LAYERS=1` the Rust LLE gives host output for layers B and C (Glass Pad 0.002560, Pillow Fight 0.005228 peak); layer A is bit-identical on and off. | EMPIRICAL, [lle-sy-layers-measured](lle-sy-layers-measured.md) s2 (one run, stand-in sample) |
| Levels against native for B and C programs are **not** a native error: the run lacked the program's own samples and piano layers, and the window was shorter than the pad attack. | EMPIRICAL, same note s3 |

**There is no in-repo measurement of a native B or C Sample level or shape error against the LLE or hardware.** All B/C LLE runs used one stand-in sample for every layer, so they cannot separate a native error from the stand-in.

## 3. Points that could differ and are not measured

| # | Point | Status |
|---|---|---|
| 1 | Level of one real sample on B or C against A (the FX1 gain path may differ per layer; PR 982 measured layer A only) | open |
| 2 | Voice allocation: native has three independent voice sets; the SY has a shared voice record array (`DM(0x92433)` is voice 0's word) | open: shared-pool stealing when layers B and C play together |
| 3 | Per-layer FX1 gain and the constant 0.000421 on the B/C bus of three programs | open ([lle-sy-layers-measured](lle-sy-layers-measured.md) follow-up 3) |
| 4 | Sample start, loop and release on B and C | open: the same SY code runs, no layer-specific data seen |
| 5 | Velocity layers on B and C | open: the zone lookup is layer independent in native |
| 6 | Boot recall of a program with a B-only sample | open: needs the flash mount ([ffs-mount](ffs-mount.md)) |

## 4. Measurement plan for a local session (firmware present)

Programs: `python tools/sy_slot_census.py --programs factory_programs/Program --ns4 target/release/ns4` lists the 14 programs with no sample on A and the 53 with B or C as well. Start with Pillow Fight (B, C), Glass Pad (B), Bell Strings (C), control Acoustic Guitar (A).

Hold the note 1.5 s (a pad attack is about 1 s) and capture 2.5 s on both paths; 24 kHz engine ticks = seconds x 24,000, so note-on tick 312 (0.013 s), note-off tick 36312 (1.513 s), 60,000 ticks.

```bash
# LLE, flag on, own sample bound on every sample layer (flash mount for the program's own sample)
NS4_LLE_SY_LAYERS=1 cargo run --release -p nord-tools --bin lle_engine_run -- --dir $D --ticks 60000 \
  --note-on 312:60:100 --note-off 36312:60 --boot-log $D/boot_log.jsonl --volume 127 \
  --sample $D/arm/sample.nsmp4 --wav lle_layer.wav
# golden replay with the same flag (D350)
NS4_LLE_SY_LAYERS=1 cargo run --release -p nord-tools --bin lle_golden -- <args as in lle-sy-layers-measured s2>
# native, same program and events (events.json: note 60 vel 100, on 0.013 s, off 1.513 s, as in a52-end-to-end),
# one layer at a time (edit the scene mask) and all three; the capture must also last 2.5 s
cargo run --release -p nord-core --bin ns4 -- render-patch "Program/<bank>/<program>.ns4p" \
  --backup <backup.ns4b> --events events.json --wav native.wav
python tools/compare_core_lle.py native.wav lle_layer.wav --core-on 0.013 --core-off 1.513 \
  --lle-on 0.013 --lle-off 1.513 --json compare.json
```

Compare per layer: peak and rms (dB), onset delay, release tail, with the same sample on A, B and C in turn (edit the program so only one layer sounds). The pass criterion is that the native-minus-LLE level offset is the same for A, B and C within 1 dB.

## Implications

- No native change: B and C share the voice path and law of A, now pinned by `engine/tests_sample_layers.rs`. Default audio unchanged.
- Any native B/C correction must wait for the local measurement; the existing B/C runs cannot support it.

## Follow-ups

- Local session: section 4, with the program's own sample (not the stand-in) and piano layers bound. Tracked in OQ75 and bean `ns4-sbc1`.
- Update 2026-12-21 (D400): the LLE side was run for the 41 `sample_bc` programs with the stand-in sample and a per-program boot log, 41 of 41 compare ([lle-sy-layers-census](lle-sy-layers-census.md)). The rows of s1 and s2 that had no reproducible check (`VERIFIED (code read)`) were retagged ASSUMED, or cite the test or the `grep` that backs them. The own-sample level (s4) is still open.
- If the offset differs between layers, add a per-layer constant behind an opt-in flag and decide with the owner (new D entry).

## 5. Own-sample run: the LLE does not give B or C their own level (2026-12-22)

- **Checked:** 2026-12-22, OS v1.66 images, factory backup `RevK v1.66`, release `lle_engine_run` with `NS4_LLE_SY_LAYERS=1` and a boot log captured per variant (`tools/arm_bulk_tables.py capture --eeprom`), 60,000 ticks (level law check: 6,000).
- **Method:** one Sample layer of a factory program (settings and FX rack) moved to slot A, B or C; every other organ, piano and synth layer disabled; the program's own `.nsmp4` passed as `--sample`. The variant generator was a local script and is not committed, so every row here is EMPIRICAL.

| Settings taken from | Host level, B variant minus A variant | Level of the layer left in slot A (A variant, B variant) | `40 log10` of their ratio |
|---|---|---|---|
| Acoustic Guitar, layer A | +2.98 dB | 0.843, 1.0 | +2.97 dB |
| Pillow Fight, layer B | -3.98 dB | 1.0, 0.795 | -3.98 dB |
| Pillow Fight, layer C | -0.34 dB | 0.811, 0.795 | -0.35 dB |
| Glass Pad, layer B | -3.03 dB | 0.591, 0.496 | -3.04 dB |
| Bell Strings, layer C | +5.41 dB | 0.732, 1.0 | +5.42 dB |

| Finding | Evidence | Tag |
|---|---|---|
| In a single-layer B or C variant the voice does not use SY frame words 2..5: the host output is the same with the layer routes on and off | Acoustic Guitar B and C variants and Pillow Fight B variant | EMPIRICAL |
| Its level follows the fader of the disabled layer A, not its own | B minus A variant is one constant gain (residual under -116 dB) equal to the table above; setting only the disabled layer A to level 0.3 changes a B or C variant by -20.96 dB (`(0.3)^2` = -20.92 dB) | EMPIRICAL |
| The ARM writes each layer's `(v / 127)^2` to that layer's own word | FX core 1 boot log: `DM(0xC28D1/2)` layer A, `DM(0xC28E0/1)` layer B, `DM(0xC28EF/F0)` layer C; disabled layers hold 1.0 or their own level | EMPIRICAL |
| The harness port offsets agree with the FX1 input stage | listing `0x121394..0x121694` of `FX/core1_sram.bin` (`tools/sharc_visa.py`, byte offsets `0x242728..0x242D28`): offsets `+0x00`, `+0x08`, `+0x10` of the block are summed into `DM(0xC0458)`, `DM(0xC0460)`, `DM(0xC0468)` | EMPIRICAL (read once) |
| Programs with layers B and C beside an enabled layer A do reach words 2..5 | Pillow Fight unedited: silent with the routes off, -48 dBFS rms with them on | EMPIRICAL |
| An edited variant with layers A and B both enabled gave no usable voice | Acoustic Guitar, A at level 0.3 plus B or C: silent with the routes off; with them on, -59 to -62 dBFS peak, uncorrelated with the single-layer voice | EMPIRICAL, cause unknown |

Native minus LLE over the held note in the A variants, with each program's own sample: -9.4, -11.1, +3.0, -0.4, 0.0 dB (table order). The waveform correlation of `tools/compare_core_lle.py` is 0.94, 0.44, 0.16, 0.00 and 0.56 (same order), so these are not level parity figures.

**Conclusion.** Section 4's pass criterion (same offset on A, B and C) cannot be tested with single-layer variants: the LLE level of B or C is layer A's. Whether the frame word of a lone B or C voice is a harness effect (the stand-in bind) or what the firmware does is not decided. No native change.

### 5.1 Cause: the SY output word counts enabled layers

`lle_engine_run --dump-msgs` on the variants, message `DM(0x92433)` (the voice record word `rec+0x33`):

| Enabled synth layers (Sample voice) | Word sent | Tag |
|---|---|---|
| A only | 0 | EMPIRICAL |
| B only | 0 | EMPIRICAL |
| C only | 0 | EMPIRICAL |
| A (level 0.3) and B | 2 | EMPIRICAL |
| A (level 0.3) and C | 2 | EMPIRICAL |
| Pillow Fight unedited (A, B, C) | 2 for the first Sample voice (B) | EMPIRICAL |

So in these one-note cases the word is `2 x` the rank of the layer among the enabled ones, not `2 x` the layer letter ([sample-sy-slots](sample-sy-slots.md) s2 saw only programs where the two agree). ARM `0xC01E1410` forms it as twice a slot number derived from a field (`+0x24`) of a per-layer object, and `0xC01E18A4` stores it (static read with capstone, EMPIRICAL). The layer level words stay by letter (`DM(0xC28D1)`, `0xC28E0`, `0xC28EF`), and no integer word of the FX boot log differs between the A-only and B-only variants, so nothing seen tells FX1 that slot 0 holds layer B.

**Open.** Whether the hardware does the same, or the harness misses a step (who writes the `+0x24` field, or a second FX input map). A hardware check settles it: on a program with only Synth layer B playing a sample, move the fader of layer A (off) and then of layer B and hear which one changes the level.

### 5.2 Validation without hardware

| Check | Result | Tag |
|---|---|---|
| Nord Stage 4 User Manual v1.6X, Synth section, "On/Off and Level" | "The morphable faders control the sound output level of each Synth Layer." | VERIFIED (document text) |
| FX boot log, A-only against B-only variant, all words including floats | 28 words differ, each one mirrored by another (the per-layer blocks swap); no routing word | EMPIRICAL |

The documented design is that fader B controls layer B, so the measured behaviour (lone B follows fader A) is very likely a harness gap rather than firmware behaviour (ASSUMED: inference, not measured on a keyboard). Next step if pursued: trace the writer of the `+0x24` slot field on the ARM.

### 5.3 ARM trace of the slot number

Unicorn run of the v1.66 ARM image (the `tools/arm_dsp_capture.py` rig with code and memory-write hooks in a local script), note 60:

| Step | Address | Observation | Tag |
|---|---|---|---|
| Part objects get a fixed index at `+4` | `0xC01ED5EC` (constructor) | written once at boot, never after | EMPIRICAL |
| The index is copied to a table entry at `0xC0563664` | `0xC01E3AB8` | B only: 0; A and B: 1 for the second part | EMPIRICAL |
| The entry is copied to the layer object `+0x24` | `0xC01E22E8`, `0xC01E09D8` | then sent as `2 x` value to `DM(0x92433)` | EMPIRICAL |

A lone B or C sample layer uses the first part object. No skipped or uninitialised step was seen on this path, so the rank numbering is the ARM code's own behaviour. This revises s5.2: if the harness differs from the keyboard, the difference is downstream (something that maps part to layer for the FX chip and is absent from the captured messages, for example a path outside the DSP ports), not in the slot number. **ASSUMED** that such a mapping exists, because the manual gives each layer its own fader. No engine or LLE change is made without it.

### 5.4 Search for a part-to-layer mapping on the FX side: none found

A-only (`acou_0`) against B-only (`acou_1`), same stand-in sample.

| Checked | Result | Tag |
|---|---|---|
| Readers of the part table `0xC0563664` (literal search, `0xC0100000..0xC0280000`) | `0xC01E09D4`, `0xC01E1424`, `0xC01E22C4`, `0xC01E3A98`, `0xC01ED6C8`: voice assignment, voice update and init; no FX send seen on the paths read | EMPIRICAL (static, partial) |
| All ARM to DSP messages of a note run (`lle_engine_run --dump-msgs`, last value per address) | SY: identical. SMP and FX core 2: identical. FX core 1: 28 words, all per-layer blocks swapping | EMPIRICAL |
| ARM stores outside RAM (Unicorn hook, boot to note) | differences in the DSP ports (`0x6200....`, the messages above), EMIFA CS2 `0x60000020/24` and SPI1 `0x01E12038`; the last two are not decoded | EMPIRICAL |

So nothing decoded tells FX1 that slot 0 holds layer B. Left open: the CS2 and SPI1 writes (panel, display and FPGA side, not modelled), or the keyboard really behaving like this. A mirrored swap could also hide a per-block input select, although the FX1 input stage read here uses fixed offsets. A fader test on a keyboard settles it.

### 5.5 Correction: the word is a voice position, not a layer bus

[lle-fx-routing](lle-fx-routing.md) s5 (D1106) shows that the SY frame goes to the three synth cores (PNO core 2, ORG core 1, ORG core 2), with voice `v` at frame word `80 c + 2 v`; a six-note chord used words 0 to 10. Words 2..5 are voices 1 and 2, not layers B and C, so the premise of the `NS4_LLE_SY_LAYERS` ports used in s5 does not hold.

| Effect on s5 to s5.4 | Tag |
|---|---|
| "A lone B or C voice follows layer A's fader" describes the `NS4_LLE_SY_LAYERS` harness route, which copies SY words straight into the FX1 layer inputs. It says nothing about the keyboard. | EMPIRICAL (harness) |
| The `2 x rank` reading of `DM(0x92433)` holds only for the one-note cases measured; with more notes the word follows the voice. | EMPIRICAL |
| The missing "part-to-layer mapping on the FX side" (s5.3, s5.4) is not needed: the first thing to check is the synth-core path of lle-fx-routing s5, where a voice's layer is applied before the audio reaches FX1. Not traced here. | ASSUMED |

## 6. Per-layer offset with the program's own sample: none (2026-12-22)

Work-around for s5: the disabled layer A gets the level and FX rack of the Sample layer (B or C), so the lone voice in slot 0 goes through the chain it would have had. Same five programs, own samples, 60,000 ticks, note 60.

| Compared with the same patch on layer A | LLE (`NS4_LLE_SY_LAYERS=1`) | Native (`ns4 render-patch`) | Tag |
|---|---|---|---|
| B, five programs | bit-identical | bit-identical | EMPIRICAL |
| C, four programs | bit-identical | bit-identical | EMPIRICAL |
| C, Bell Strings | equal (residual -112 dB) | same level and near-equal magnitude spectrum (-21 dB), shifted by 1,813 samples (38 ms, peak correlation 0.988); cause not traced | EMPIRICAL |

So neither side adds a level offset for layer B or C: native minus LLE for B and C is the layer A figure of s5 (held rms -9.4, -11.1, +3.0, -0.4, 0.0 dB; waveform correlation low, so this is not parity). The LLE half is by construction (the voice sits in slot 0 with a copy of its own chain); it shows the sample voice does not depend on the layer, not how the keyboard routes it (s5.4).

**Left open:** the part-to-layer routing (s5.4, hardware) and the sample-voice level and waveform gap itself, which is the same on all layers.

## 7. Native A, B and C over the whole factory bank (2026-12-23)

- **Checked:** 2026-12-23, factory backup `RevK v1.66`, native engine only.
- **Method:** every enabled Sample layer of every factory program, alone, moved with its settings and FX rack to slot A, B and C in the decoded program; its own `.nsmp4`; note 60, velocity 100, 1.25 s held and 0.25 s release at 48 kHz. Test `crates/nord-core/tests/real_bank_sample_layers.rs` (four programs of s5 and s6 by default; `NS4_SAMPLE_LAYERS_ALL=1` for the bank).

```bash
NS4_SAMPLE_LAYERS_ALL=1 cargo test --release -p nord-core --test real_bank_sample_layers -- --nocapture
```

| Result | Value | Tag |
|---|---|---|
| Sample layers, programs | 213 in 384 | VERIFIED (test output) |
| Layers bit-identical in slots A, B and C | 213 of 213 | VERIFIED |
| Of those, audible at this note | 200 (13 are silent in all three slots; cause not traced) | VERIFIED |
| Bell Strings, the layer C settings in slot A against slot C | bit-identical, no shift | VERIFIED |

So the 38 ms shift of s6 does not come from the engine loading or rendering the decoded layer; it belongs to the variant files of that run, whose generator is not committed (cause not traced). The test moves decoded settings; it does not check that the file bits of layers B and C are decoded like those of layer A.

**Decision on a switch:** none for layers B and C. No measurement shows a layer-dependent difference to correct: the engine treats the slots alike, the LLE gives no own B or C figure (s5.5), and with layer A carrying the same chain it gives no offset (s6). OQ75 keeps the two open points: the keyboard's layer routing, and the sample-voice gap that all layers share.

