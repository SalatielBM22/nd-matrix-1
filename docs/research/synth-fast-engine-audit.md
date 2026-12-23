# Research: fast synth engine audit against the factory synth programs

- **Checked:** 2026-11-28
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (384 `.ns4p`, 119 programs with SAMPLES `.nsmp4`; sha256 prefix `287e80ddaf1725d0`), read by `cargo run --release -p nord-tools --bin synth_usage` (this PR); the code of `crates/nord-core/src` at the commit of this branch (default `FirmwareOptions::default()`, `render_opts.rs:468`); the research notes and specs cited per row ([synth-engine](../specs/synth-engine.md), [cbin-and-presets](../specs/cbin-and-presets.md) s4.1 and s5.8, [synth-validation](synth-validation.md), [synth-wave-models](synth-wave-models.md), [synth-unison-level](synth-unison-level.md), [synth-filter-t3](synth-filter-t3.md), [synth-resonance-law](synth-resonance-law.md), [synth-cutoff-voice-law](synth-cutoff-voice-law.md), [synth-env-law](synth-env-law.md), [default-flip-audit](default-flip-audit.md), [dsoundman-synth-lfo](dsoundman-synth-lfo.md), [synth-sustped](synth-sustped.md), [arp-fw-vs-native](arp-fw-vs-native.md), [synth-sample-kernel-rule](synth-sample-kernel-rule.md), `arm-edit-params.csv`).
- **Question:** which synth parameters and values do the factory programs actually use, how does the fast (HLE) synth engine handle each one by default (exact, approximate, ignored, unreachable), and which gaps are most likely audible across the factory set, ranked by (programs affected) x (expected audibility)? What does each top gap need (firmware fact, LLE trace once SY1SY2 and SMP are driven offline, hardware recording)?

This is a reading of the code and of derived counts. It makes no audio claim: no render was compared with hardware here. Counts are derived numbers only; no bank bytes and no per-program dump are stored (D20, D128). Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Method

- **Histogram.** `synth_usage` decodes every `.ns4p` of the backup (`CbinFile::decode_program`), keeps the Synth layers that sound (bit of layer A, B or C set in the exact scene I or II mask, `default_layer_a`, the firmware routing rule of `engine/routing.rs`), and counts per parameter value the layers and the programs. A bank without the file is not an error: the tool prints a note and exits 0, and its bank test returns early. Reproduce: `cargo run --release -p nord-tools --bin synth_usage -- ".reference/<backup>.ns4b" --md --out target/synth-usage.md` (JSON without `--md`; keep dumps in git-ignored `target/`).
- **Facts beyond the decoder.** `SynthLayerDecoded` does not carry five firmware fields. The tool reads them from the packed Synth block (`SynthPresetDecoded::pack` keeps every undecoded bit): `kPStickEnable` (layer `+66`), `kPitchStickRange` (`+67`), `kKbdHoldEnableLayer` (`+134`), `kSmpDynamic` (sound `+125`), `kSmpTimbre` (sound `+354`). Offsets are the order chain of `tools/ns4_fw_order_check.py` (VERIFIED order and width, 0 problems). For SAMPLES layers it also parses the `.nsmp4` (zones, velocity ranges, loops, channels).
- **Classification.** Read from the code with the engine defaults (`FirmwareOptions::default()`: strip chain, stage oscillators, P table, knob laws, firmware velocity, firmware morph, firmware arpeggiator walk and gate, layer law, key kernels ON; stage3, fw env law, fw ADR law, settled rates, filter gain and law, osc env morph, unison weights, wave bank, `sample_pitch_fw`, synth sustain pedal, `measured_laws` OFF). Classes: **EXACT** (matched to firmware or oracle within a stated tolerance, test named), **APPROX** (fitted or assumed), **IGNORED** (decoded, no effect), **UNREACHABLE** (code exists, default path never reaches it), **PLACEHOLDER** (stand-in of another kind). EXACT\* means the stage core is equal to the SHARC oracle while its level row, its Osc Ctrl link or its P words are not firmware derived. File and line numbers are relative to `crates/nord-core/src` and were opened on this branch; they drift with edits.
- **Ranking.** `score = programs affected x audibility`. Programs and layers come from the bank (predicates in `synth_usage/gaps.rs`). Audibility 1 to 5 is a reviewer judgement, tag ASSUMED: 5 = wrong kind of sound or missing feature heard on a single note, 4 = clearly audible level, tone or modulation error, 3 = audible in a careful A/B, 2 = needs a specific gesture or is unverified, 1 = only under rare conditions. The reason is given per gap in section 5.

## 2. Parameter inventory (firmware and program format)

Firmware edit ids of the Synth section (`docs/research/arm-edit-params.csv`, rows 298 to 384) and where each lands. "Decoded" = field of `SynthLayerDecoded` or of the program header; "wired" = reaches the engine by default.

| Group | Firmware field (`Edt_Syn_k...`) | Program bits (block-relative) | Decoded | Wired by default |
|---|---|---|---|---|
| Oscillator | `Mode` (Osc / Sample), `OscBank` (type 0 ANALOG, 1 FM-H, 2 FM-I, 3 WAVE), `OscCat`, `OscWave`, `SmpId` | layer `+8`, `+26`; sound `+10`, `+15`, `+19` | yes | yes (see section 4) |
| Oscillator | `OscCtrl` (+ Wheel / A.T. / Pedal morph) | sound `+25` (7b + 3x8b) | yes | partly (section 4.5) |
| Oscillator | `OscTuneFine` (-50..50), `OscTuneCoarse` (-24..24), `OctaveShift` (-6..6) | sound `+56`, `+63`; layer `+62` | yes (octave clamped to -2..2) | not for SAMPLES |
| Oscillator | `OscUnison` 0..3 | layer `+306` | yes | VA and WAVE paths only |
| Oscillator | `SmpDynamic` (Natural / No Dyn / Fast Atk), `SmpTimbre` (BRIGHT) | sound `+125`, `+354` | **no** | no |
| Osc envelope | `OscEnvAtk`, `Dcy`, `Rls`, `Amt` (-60..60, + morph), `Dst`, `Vel` | sound `+71`, `+78`, `+85`, `+92`, `+123`, `+124` | yes (Amt morph opt-in) | approximate |
| LFO | `LFODst` (Off / Osc Ctrl / Pitch / Filter), `LFOWave` 0..4, `LFOClkEnable`, `LFORateClkDiv` (+ morph), `LFOAmt` (+ morph) | sound `+127`, `+129`, `+132`, `+133`, `+164` | yes | clock sync ignored |
| Vibrato | `VibMode` (none, ON, DLY, WHL, A.T., PED), `VibDly`, `VibRate`, `VibAmt` | layer `+72`, `+372`; sound `+341`, `+348` | yes | WHL, A.T. unwired |
| Amp envelope | `AmpEnvAtk`, `Dcy`, `Rls`, `Vel` (0..3) | sound `+195`, `+202`, `+209`, `+216` | yes | yes (stale tables) |
| Filter | `FltType` 0..5, `FltEnable`, `FltFreq` (+ morph), `FltRes` (+ morph), `FltKbdTrk` 0..3, `FltDrive` 0..3, `FltEnvAmt` (+ morph), `FltEnvAtk`, `Dcy`, `Rls`, `FltEnvVel` | sound `+218`, `+340`, `+221`, `+252`, `+283`, `+285`, `+287`, `+318`, `+325`, `+332`, `+339` | yes | Drive ignored, type 3 stand-in |
| Voice | `VoiceMode` (poly, mono, legato), `VoicePrio`, `GlideRate` | layer `+77`, `+79`, `+81` | yes | yes (unverified semantics) |
| Performance | `PStickEnable`, `PitchStickRange` (0..9), `SustainEnable`, `KbdHoldEnableLayer` | layer `+66`, `+67`, `+71`, `+134` | Sustain only (program header); the others **no** | no |
| Arpeggiator | `ArpRun`, `ArpMode` (Arp / Poly / Gate), `ArpDir`, `ArpZigZag`, `ArpRange`, `ArpKbdSync`, `ArpClkEnable`, `ArpRateClkDiv` (+ morph), `ArpPtnEnable`, `ArpPtnLen`, `ArpPtnAcc`, `ArpPtnDur`, `ArpPtnPan` | layer `+135..+306` | yes | yes (evidence on one program) |
| Layer | level (+ morph), pan, `KbZone`, scene I and II masks, split | program `+18`, `+111`; layer `+58` | yes | pan unused |
| FX | one `0x36` chain per layer: Mod 1, Mod 2, Amp, EQ, Comp, Delay (+ feedback FX), Reverb, each with morph | synth block bytes `328..493` | yes | engine models and firmware ports (section 4.6) |

There is no per-layer FX send level: each layer owns its chain. Polyphony is not a program field; stealing is firmware behaviour.

## 3. Factory usage histogram (`layers / programs`)

289 of 384 programs have a sounding Synth layer (581 layers: 114 programs with one layer, 58 with two, 117 with three). Values are `layers/programs`; interval labels are reading aids (ASSUMED edges). The full table with every value comes from the tool.

**Oscillator**

| Parameter | Values (layers/programs) |
|---|---|
| `octave` | 0 450/261; 1 77/67; -1 43/35; 2 8/8; -2 3/3 |
| `osc.analog.category` | PURE 90/61; SHAPE 64/50; SUPER 57/47; MULTI 44/43; SHAPE SINE 32/30; SYNC 18/16; MISC 8/8; SUB OSC 1/1 |
| `osc.analog.wave` | PURE:2 49/34; SUPER:0 46/41; MULTI:1 34/33; SHAPE:1 26/20; PURE:6 25/22; SHAPE:2 20/16; SHAPE:0 16/16; SHAPE SINE:0 10/10; SHAPE SINE:5 8/6; MULTI:4 6/6; PURE:0 6/4; PURE:3 6/5; SYNC:2 6/6; SUPER:3 5/3; MULTI:2 4/4; SHAPE SINE:2 4/4; SHAPE SINE:4 4/4; MISC:0 3/3; MISC:2 3/3; SHAPE SINE:1 3/3; SHAPE SINE:3 3/3; SUPER:1 3/3; SYNC:3 3/3; SYNC:6 3/3; MISC:1 2/2; PURE:1 2/2; PURE:4 2/2; SUPER:2 2/2; SYNC:4 2/2; SYNC:7 2/2; SHAPE:3 1/1; SHAPE:4 1/1; SUB OSC:0 1/1; SUPER:4 1/1; SYNC:1 1/1; SYNC:8 1/1 |
| `osc.ctrl` | <0.05 356/205; 2.5..5 104/80; 0.05..2.5 59/45; 5..7.5 42/37; >=7.5 20/18 |
| `osc.ctrl.morph` | none 559/286; wheel 21/17; at 1/1 |
| `osc.fm.type` | FM-H 28/20; FM-I 10/7 |
| `osc.mode` | Analog 314/193; Sample 215/119; Fm 38/25; Wavetable 14/12 |
| `osc.sample.category` | Strings Ensemble 72/53; Brass Ensemble 26/19; Choir 23/17; Mellotron 18/14; Guitar_Plucked 15/14; Bass 13/12; Percussion Tuned 13/10; Organ 12/7; Wind Solo 8/5; Strings Analog 5/5; Wind Ensemble 5/5; Brass Solo 3/3; Accordion_Harm 1/1; Orchestral 1/1 |
| `osc.wave.category` | DIGITAL 8/6; BELLS/TINES 3/3; KEYS 2/2; ORGAN 1/1 |
| `osc.wave.id` | BELLS/TINES:0 2/2; DIGITAL:13 2/1; BELLS/TINES:3 1/1; DIGITAL:0 1/1; DIGITAL:11 1/1; DIGITAL:12 1/1; DIGITAL:2 1/1; DIGITAL:7 1/1; DIGITAL:8 1/1; KEYS:0 1/1; KEYS:6 1/1; ORGAN:0 1/1 |
| `pitch.coarse_semi` | 0 549/286; -12 13/10; +12 12/12; +7 4/3; -24 2/2; +9 1/1 |
| `raw.smp_dynamic` | 0 197/113; 1 9/5; 3 5/3; 2 4/2 |
| `raw.smp_timbre` | 0 215/119 |
| `sample.channels` | stereo 154/92; mono 61/47 |
| `sample.loop` | looped 159/97; one-shot 55/42; mixed 1/1 |
| `sample.velocity_layers` | 2 198/113; 3+ 17/15 |
| `sample.velocity_partial_range` | yes 215/119 |
| `sample.zones` | >=21 206/115; 6..21 9/9 |

**Filter**

| Parameter | Values (layers/programs) |
|---|---|
| `filter.cutoff.morph` | none 484/258; wheel 94/54; at 3/3 |
| `filter.cutoff_hz` | 200..800 254/162; <200 111/79; 800..3000 100/70; >=10000 91/60; 3000..10000 25/19 |
| `filter.drive` | 0.00 470/244; 0.33 78/55; 0.67 21/20; 1.00 12/12 |
| `filter.env_amount` | <0.05 176/118; 0.25..0.5 133/93; 0.5..0.75 116/83; 0.05..0.25 104/71; >=0.75 52/36 |
| `filter.env_amount.morph` | none 560/285; wheel 21/15 |
| `filter.env_dedicated` | on 581/289 |
| `filter.env_velocity` | off 437/240; on 144/88 |
| `filter.kb_track` | 0 249/152; 2 170/99; 1 136/88; 3 26/19 |
| `filter.on` | on 444/233; off 137/86 |
| `filter.resonance` | <0.05 340/202; 0.05..0.25 103/77; 0.25..0.5 62/42; >=0.75 52/40; 0.5..0.75 24/21 |
| `filter.resonance.morph` | none 574/288; wheel 7/5 |
| `filter.type_decoded` | Lp24 247/159; Lp12 226/136; Ladder24 70/53; BandPass 24/18; HighPass 14/11 |
| `filter.type_raw` | 1 247/159; 0 172/107; 2 70/53; 3 54/41; 4 24/18; 5 14/11 |

**Envelopes**

| Parameter | Values (layers/programs) |
|---|---|
| `amp.attack_ms` | <5 371/216; 5..50 101/70; 50..500 80/61; 500..5000 26/20; >=5000 3/3 |
| `amp.decay_ms` | hold 479/262; 500..5000 48/36; >=5000 43/32; 50..500 9/7; 5..50 2/2 |
| `amp.release_ms` | 500..5000 268/153; 50..500 250/171; 5..50 29/23; <5 25/17; >=5000 5/5; hold 4/4 |
| `amp.velocity` | 0 232/146; 1 166/114; 2 157/105; 3 26/23 |
| `oscenv.amount` | 0 499/261; +<0.34 31/27; +0.34..0.67 27/21; +>=0.67 16/11; -<0.34 5/4; -0.34..0.67 3/3 |
| `oscenv.amount.morph` | none 571/285; wheel 7/6; at 3/3 |
| `oscenv.decay_ms` | 50..500 27/20; 500..5000 25/21; >=5000 25/19; 5..50 3/3; hold 2/2 |
| `oscenv.target` | osc_ctrl 70/48; pitch 12/9 |
| `oscenv.velocity` | off 46/35; on 36/25 |

**LFO and vibrato**

| Parameter | Values (layers/programs) |
|---|---|
| `lfo.amount` | 0.05..0.34 105/83; <0.05 31/25; 0.34..0.67 16/14; >=0.67 4/3 |
| `lfo.amount.morph` | none 578/289; wheel 3/2 |
| `lfo.dest` | Off 425/226; OscCtrl 66/50; FilterCutoff 52/38; OscPitch 38/33 |
| `lfo.mst_clk` | off 143/100; on 13/10 |
| `lfo.rate.morph` | none 579/289; at 1/1; wheel+at 1/1 |
| `lfo.rate_hz` | 2..8 61/49; <0.5 43/30; 0.5..2 37/32; >=30 8/7; 8..30 7/7 |
| `lfo.shape` | Triangle 134/96; SampleAndHold 10/8; Square 7/6; SawDown 4/3; Saw 1/1 |
| `vibrato.amount` | 3..6 59/43; 1..3 26/23; >=6 23/14; <1 1/1 |
| `vibrato.mode` | none 472/235; DLY 46/38; WHL 33/22; A.T. 17/10; ON 13/11 |

**Voice, arpeggiator, layer**

| Parameter | Values (layers/programs) |
|---|---|
| `arp.direction` | UP 33/22; UP/DOWN 10/9; RANDOM 4/3; DOWN 2/2 |
| `arp.kb_sync` | off 47/30; on 2/2 |
| `arp.mode` | Arp 26/20; Poly 17/14; Gate 6/5 |
| `arp.mst_clk` | on 36/21; off 13/11 |
| `arp.pattern_on` | off 27/23; on 22/16 |
| `arp.pattern_stored` | on 48/32; off 1/1 |
| `arp.range_raw` | <1 27/21; 32..64 12/11; 1..32 8/7; 64..96 1/1; >=96 1/1 |
| `arp.run` | off 532/277; on 49/32 |
| `arp.zigzag` | off 40/27; on 9/7 |
| `layer.kb_zone_code` | 5 330/181; 9 166/86; 6 32/25; 0 30/25; 4 12/8; 1 4/4; 2 4/2; 10 2/2; 3 1/1 |
| `layer.level` | 0.5..0.75 261/171; >=0.75 204/160; 0.25..0.5 79/66; <0.25 37/32 |
| `layer.level.morph` | none 540/279; wheel 39/23; at 2/2 |
| `layer.pan` | <0.01 514/279; 0.01..0.25 29/25; 0.75..0.99 20/19; centre 9/5; 0.5..0.75 5/5; 0.25..0.5 3/3; >=0.99 1/1 |
| `layer.sustped` | on 577/288; off 4/4 |
| `program.synth_layers_sounding` | 3 117/117; 1 114/114; 2 58/58 |
| `raw.kb_hold_layer` | 1 542/276; 0 39/26 |
| `raw.pitch_stick_range` | 1 565/283; 8 7/3; 9 6/4; 0 1/1; 5 1/1; 7 1/1 |
| `raw.pstick_enable` | 1 561/284; 0 20/11 |
| `unison` | 0 363/213; 3 91/72; 1 70/51; 2 57/47 |
| `voice.glide` | <0.05 529/272; 2..5 24/17; 0.05..2 17/12; >=5 11/8 |
| `voice.legato` | off 545/276; on 36/25 |
| `voice.mono` | off 533/275; on 48/34 |
| `voice.priority` | none 567/289; HI 11/9; LO 3/3 |

**Per-layer FX (enabled units)**

| Parameter | Values (layers/programs) |
|---|---|
| `fx.amp.type` | 0 218/123; 256 94/55; 201 10/5; 424 10/8; 168 7/5; 101 5/2; 457 2/2; 50 2/2; 118 1/1; 33 1/1; 340 1/1 |
| `fx.comp` | on 108/58 |
| `fx.delay.fb_fx_type` | 0 97/54; 1 37/27; 7 12/8; 4 10/7; 6 10/8; 11 6/5; 10 5/3; 3 5/3; 2 3/1; 8 3/3; 5 2/1; 9 1/1 |
| `fx.delay.mode` | 1 93/59; 0 46/26; 2 31/20; 3 21/14 |
| `fx.eq` | on 370/192; off 211/134 |
| `fx.mod1.type_raw` | 0 48/35; 10 14/8; 2 8/8; 5 2/2; 1 1/1; 6 1/1 |
| `fx.mod2.type_raw` | 5 76/45; 4 42/32; 7 14/13; 6 12/9; 0 10/6; 10 8/6; 2 5/3; 3 4/2; 8 3/1; 9 1/1 |
| `fx.reverb.type_raw` | 3 213/123; 4 202/108; 5 45/27; 2 36/23; 1 18/13; 0 10/8 |

**Cross-parameter**

| Parameter | Values (layers/programs) |
|---|---|
| `combo.osc_arp` | Analog/arp0 22/16; Analog/arp1 10/10; Analog/arp2 5/4; Sample/arp1 4/2; Fm/arp0 2/2; Fm/arp1 2/2; Sample/arp0 2/2; Fm/arp2 1/1; Wavetable/arp1 1/1 |
| `combo.osc_filter` | Sample/type1/off 127/79; Analog/type0/on 102/74; Analog/type1/on 90/70; Analog/type2/on 65/49; Sample/type0/on 35/22; Analog/type3/on 25/23; Analog/type4/on 22/17; Fm/type0/on 20/15; Sample/type1/on 20/17; Sample/type3/on 18/12; Analog/type5/on 10/8; Wavetable/type0/on 9/7; Fm/type3/on 8/7; Fm/type1/on 6/5; Sample/type0/off 5/5; Sample/type2/on 3/2; Sample/type5/on 3/3; Wavetable/type1/on 3/3; Sample/type3/off 2/2; Fm/type0/off 1/1; Fm/type1/off 1/1; Fm/type2/on 1/1; Fm/type4/on 1/1; Sample/type2/off 1/1; Sample/type4/on 1/1; Wavetable/type3/on 1/1; Wavetable/type5/on 1/1 |
| `combo.osc_lfo` | Analog/OscCtrl 50/40; Analog/OscPitch 34/30; Analog/FilterCutoff 27/22; Fm/OscCtrl 7/4; Wavetable/FilterCutoff 3/2; Fm/FilterCutoff 2/2; Sample/FilterCutoff 2/2 |
| `combo.osc_oscenv` | Fm/osc_ctrl 35/23; Analog/osc_ctrl 26/25; Analog/pitch 12/9; Wavetable/osc_ctrl 5/4; Sample/osc_ctrl 4/2 |
| `combo.osc_unison` | Sample/u0 193/111; Analog/u0 149/102; Analog/u3 79/63; Analog/u1 46/36; Analog/u2 40/34; Fm/u0 14/12; Fm/u1 12/9; Sample/u1 10/7; Sample/u2 9/7; Wavetable/u0 7/5; Fm/u2 6/5; Fm/u3 6/5; Sample/u3 3/3; Wavetable/u3 3/3; Wavetable/u1 2/2; Wavetable/u2 2/2 |
| `combo.osc_voice` | Analog/mono 40/28; Analog/legato 34/23; Sample/mono 6/4; Fm/legato 1/1; Fm/mono 1/1; Sample/legato 1/1; Wavetable/mono 1/1 |


## 4. How the fast engine handles each parameter value (defaults)

`n` = layers / programs from section 3. Where = file:line of the code that decides it (relative to `crates/nord-core/src`). Tag = provenance tag found at that code. Test = the test that pins it, `none` when no test does.

### 4.1 ANALOG oscillator waves

Path: `cbin/synth_osc.rs:36` maps (category, wave) to a legacy waveform; `synth_params.rs:66` sets `p_wave`, `stage_words`, `strip_stage`; `synth/render.rs:176` plays the firmware stage when `strip_stages` is on (default); `synth/fw_stages/mod.rs:90` maps to the stage; the stage branch at `render.rs:361` runs before the unison branch at `render.rs:366`.

| Wave (n) | Class | Where | Tag | Test | Note |
|---|---|---|---|---|---|
| PURE Sine 0 (6/4), Triangle 1 (2/2) | PLACEHOLDER | `synth/render_va.rs:74-86`, `p_table.rs:70` (idle row) | ASSUMED (`synth_osc.rs:33`) | none | stages `0x120CD0`, `0x121183` unmodelled; plain sine / naive triangle; oracle gain 1.001 for sine ([synth-osc-gain-oracle](synth-osc-gain-oracle.md)) not applied |
| PURE Saw 2 (49/34) | APPROX (helper EXACT) | `synth/hw_saw.rs:86-97`, row `p_table.rs:235` | VERIFIED helper, EMPIRICAL row 0.4 / 0.85 | `tests_hw_saw_golden.rs:210` | helper `0x12501F` within 5.9e-8; stage `0x1215FB` not a stage; row fitted on filter_bank |
| PURE Square 3 (6/5), Pulse 33 4 (2/2) | APPROX | `render_va.rs:66-73`, `synth_params.rs:39-46`, `p_table.rs:239` | ASSUMED widths 0.5 / 0.33 | `synth_params.rs:356` (widths) | PolyBLEP pulse, not stage `0x121B99`; P words give 0.175 / 0.2 / 0.25 ([synth-p-writer](synth-p-writer.md)) |
| PURE White Noise 6 (25/22) | EXACT\* | `fw_stages/laws.rs:10-60`, row `p_table.rs:286` | VERIFIED | `fw_stages/laws.rs:114` | LCG bit exact; level row 0.4 and cutoff factor 1.0 not firmware |
| SUB OSC Sub Square Saw 0 (1/1) | EXACT\* | `fw_sub.rs:19` | VERIFIED 320/320 | `fw_sub.rs:32` | never level-checked on the oracle |
| SYNC 1 (1/1), 2 (6/6), 3 Square (3/3), 6 (3/3), 7 (2/2), 8 (1/1) | EXACT\* | `fw_sync1.rs`, `fw_sync.rs`, `fw_sync3.rs`, `fw_sync6.rs` | VERIFIED 320/320 or 960/960 | `fw_sync1.rs:51`, `fw_sync.rs:82`, `fw_sync3.rs:66`, `fw_sync6.rs:126,138,150` | row idle (gain 1.0); no hardware clip for SYNC |
| SYNC Pulse 33 4 (2/2) | PLACEHOLDER | `fw_sync3.rs:20,38` | PULSE_WORD VERIFIED idle, "stays idle" ASSUMED | `fw_sync3.rs:66` | renders like wave 3 |
| SHAPE Triangle 0 (16/16) | EXACT\* core, shape word EMPIRICAL | `render.rs:148-160`, `fw_shape.rs:52`, row `p_table.rs:244` | VERIFIED stage; shape = Osc Ctrl (2 programs) | `fw_shape.rs:74`, `tests_strip.rs:155` | honours Unison (render_va path) |
| SHAPE Saw 1 (26/20) | PLACEHOLDER | `render.rs:166-173`, `p_table.rs:70` | ASSUMED | none | plain firmware-helper saw; stage `0x12169D` unmodelled; Osc Ctrl ignored |
| SHAPE Square 2 (20/16) | EXACT\* at idle shape | `fw_stages/laws.rs:79`, `render.rs:185` | VERIFIED idle | `fw_stages/laws.rs:135` | shape word fixed 0.5, Osc Ctrl IGNORED by default |
| SHAPE 3 (1/1), 4 (1/1) | EXACT\* | `fw_shape34.rs` | VERIFIED 320/320, P block ASSUMED | `fw_shape34.rs:81,96` | row idle |
| SHAPE SINE 0 (10/10), 1 (3/3), 2 (4/4), 5 (8/6) | EXACT\* at idle shape | `fw_sine_warps.rs` | VERIFIED at idle word | `fw_sine_warps.rs:114,127` | row 0.5 / 3.0 EMPIRICAL (one clip, no hold-out, sine_pluck 6.54 to 7.03) |
| SHAPE SINE 3 (3/3), 4 (4/4) | EXACT\* | `fw_sine3.rs`, `fw_sine_hp.rs` | VERIFIED; HP constant ASSUMED | `fw_sine3.rs:62`, `fw_sine_hp.rs:79` | row idle |
| MULTI 1 (34/33), 2 (4/4), 4 (6/6) | EXACT\* (words VERIFIED) | `fw_stages/words.rs:61`, `p_stage_words.rs:48` | VERIFIED words, start phases ASSUMED | `fw_stages/words.rs:171`, `p_words.rs:290,311` | row 3.8 / 2.0 EMPIRICAL on 4 clips |
| SUPER Saw 0 (46/41) | EXACT\* (words VERIFIED) | `fw_stages/words.rs:112`, `laws.rs:30` | VERIFIED words and spread law | `words.rs:171`, `tests_super_lp24_a25.rs:52` | 16 voices; LP24 factor 4.4 EMPIRICAL (one clip, [synth-super-lp24-clips](synth-super-lp24-clips.md) says 2.0 fits better) |
| SUPER 1 (3/3) | EXACT\* | `fw_super1.rs` | VERIFIED | `fw_super1.rs:49` | row 1.6 / 2.2 |
| SUPER 2 Organ (2/2), 3 (5/3), 4 (1/1) | EXACT\* core | `fw_super2.rs:192` | VERIFIED; `SUPER24_RATIOS` ASSUMED without words | `fw_super2.rs:252,263,274` | one shared table; waves differ only by words |
| MISC 0 (3/3), 1 (2/2), 2 Bell (3/3) | EXACT\* | `fw_misc.rs` | VERIFIED 320/320 | `fw_misc.rs:94,107,119` | row idle, never fitted |
| SUB OSC 1, 2; SYNC 0, 5; SHAPE SINE 6 | PLACEHOLDER (no factory use) | `cbin/synth_osc.rs:48-54` | ASSUMED | none | plain saw or sine |

### 4.2 WAVE, FM, SAMPLES

| Parameter = value (n) | Class | Where | Tag | Test | Note |
|---|---|---|---|---|---|
| WAVE, all 46 waves (14/12: BELLS/TINES 3, DIGITAL 8, KEYS 2, ORGAN 1) | PLACEHOLDER | `synth_wavetable.rs:1-28`, `render.rs:423-446`, `synth_params.rs:86` | ASSUMED flat map to a synthetic 64-table bank | `tests_osc_lfo.rs:102` | firmware stage `0x1247B6` exists (`fw_wave.rs`, VERIFIED 320/320) but is OFF (`--synth-wave-bank`); its `wave_table(wavetable_index)` passes the flat index, the registry is keyed by firmware id (code reading, not run) |
| FM-H ratio `FM_RATIOS[wave % 16]` (28/20), FM-I (10/7) | PLACEHOLDER | `synth_params.rs:82-84`, `synth/dsp.rs:6`, `synth/mod.rs:585-590` | untagged | `synth_params.rs:356` | FM-H and FM-I identical; group A..E ignored; ratio table is not the firmware list; feedback 0.25 for odd waves and sub 0.35 invented |
| FM firmware stages (`fw_fm/`) | UNREACHABLE | `fw_fm/mod.rs:10-13` | VERIFIED stages 1240/1240, 1040/1040; wiring open | `tests_fw_fm_golden.rs` | nothing in `render.rs` calls it |
| SAMPLES zone choice (215/119) | APPROX | `synth_sample.rs:138-153`, `voice_alloc.rs:100` | untagged | `synth_sample.rs:183` | first zone covering the key; nearest root otherwise |
| SAMPLES velocity layers (215/119, all with >= 2 layers) | APPROX (G01 fixed: hard edge on the file's velocity ranges) | `synth_sample.rs` `zone_for`, `LoadedSynthSample::vel_low` / `vel_high`, `synth/voice_alloc.rs:101` | ranges VERIFIED data, hard edge ASSUMED | `synth/tests_sample_velocity.rs`, `synth_sample.rs` tests | ARM selection rule, cross-fade between layers and `SmpDynamic` untraced |
| SAMPLES loop (160/97), release, zone tune | APPROX / IGNORED | `sample_osc.rs:61-110` | untagged, "unverified" in [synth-sample-kernel-rule](synth-sample-kernel-rule.md) s4 | `sample_osc.rs:252` (synthetic) | loop end = stroke end; crossfade only for synthetic zones; no release sample code |
| SAMPLES kernel by key (215/119) | EXACT | `sinc/key_rule.rs:35-41`, `render.rs:467-476` | VERIFIED rule; "key = MIDI key" ASSUMED | `sinc/key_rule.rs:71` | the firmware key includes Octave Shift, the code passes `v.note` (code reading) |
| SAMPLES 12-tap kernels | EXACT | `sample_osc.rs:30-35` | VERIFIED 5.9e-8 | `sample_osc.rs:182` | values only |
| SAMPLES pitch step (12-TET from zone root) | APPROX | `voice_alloc.rs:100-115` | untagged | `tests_sample_pitch.rs:26,65` | ARM sends a per-zone key and tune (about +3.7 semitones for the first zones) that the engine does not model; `--sample-pitch fw` OFF |
| SAMPLES fine / coarse tune (4/2), Unison (22/17), Osc Ctrl, vibrato, osc env pitch | IGNORED | `render.rs:467-496` | untagged / doc "unmodelled" | none | |
| SAMPLES `SmpDynamic` (18/10 non-zero), `SmpTimbre` (0) | not decoded | `sample_osc.rs:163` (timbre set by GUI only) | untagged | none | spec: "SAMPLE OPT dial stays dimmed" |

### 4.3 Oscillator control, pitch, unison

| Parameter = value (n) | Class | Where | Tag | Test | Note |
|---|---|---|---|---|---|
| Osc Ctrl on PURE 0-2, 6; SHAPE 1, 2; SUB; SYNC 0; MISC 0, 1 | IGNORED | `render_va.rs`, `render.rs:185` | untagged | none | |
| Osc Ctrl on PURE pulses | APPROX | `synth_params.rs:60`, `render_va.rs:66-70` | ASSUMED | `synth_params.rs:356` | width `base (1 - 0.9 ctrl)`; hardware semantics unverified |
| Osc Ctrl on SHAPE 0 | APPROX | `render.rs:148-157` | EMPIRICAL (Smooth Lead, Crunch Synth) | `tests_strip.rs:155` | shape = ctrl |
| Osc Ctrl on SHAPE 3, 4, SHAPE SINE, SUB 0, SYNC, MISC 2 | APPROX | `fw_stages/mod.rs:140-190` | ASSUMED (shape word = ctrl) | cores only | verified at the idle word only |
| Osc Ctrl on MULTI / SUPER (`s5 = ctrl`) | APPROX | `p_stage_words.rs:77-84` | VERIFIED chain, end-to-end ASSUMED | `p_stage_words.rs:127` | |
| Fine / coarse tune (fine non-zero 42 layers, coarse non-zero 32) | APPROX | `synth_params.rs:87`, `voice_alloc.rs:40` | value scales ASSUMED | `synth_params.rs:315` | `fine + 100 coarse` cents; ANALOG, WAVE, FM only |
| Octave -2..2 (n in section 3) | APPROX | `synth_params.rs:176`, `voice_alloc.rs:38` | ASSUMED | `voice_alloc.rs:331` | firmware range -6..6, unit unverified |
| Unison 0 (363/213) | EXACT (trivial) | `render.rs:119` | none | `voice_alloc.rs` unison test | |
| Unison 1, 2, 3 ratios (70/51, 57/47, 91/72) on the VA and WAVE paths | EXACT ratios | `synth_tables.rs:38,54` | VERIFIED ratios (`0x2f9ee8`), EMPIRICAL count and channels | `synth_tables.rs:128`, `voice_alloc.rs:241` | evidence: one pure-saw clip |
| Unison level `1 / sqrt(N)` | APPROX, known 3 to 6 dB low | `render.rs:118-131` | EMPIRICAL | `tests_strip.rs:275,296` | firmware weights `0.92388 / 0.38268` VERIFIED but OFF |
| Unison on stage waves (127 layers) | **IGNORED** | `render.rs:361` before `:366` | untagged | none | 33 of 45 ANALOG waves play their fixed P-word unison |
| Unison on SAMPLES, FM (46 layers) | IGNORED | `render.rs:453-496`, `synth/mod.rs:429-431` | doc "unmodelled" | none | |

### 4.4 Filter, envelopes

| Parameter = value (n) | Class | Where | Tag | Test | Note |
|---|---|---|---|---|---|
| Type 0 LP12 (172/107), 1 LP24 (247/159) | EXACT stage, APPROX unit | `fw_filter.rs:65-72`, factors `p_type.rs:18-23`, rows `p_table.rs:260-304` | stage VERIFIED; factors 1.4 / 1.0 EMPIRICAL | `fw_filter.rs:408`, `tests_fw_filter_golden.rs:203` | oracle gain +4.65 dB (LP12) absorbed into fitted rows |
| Type 2 LP M (70/53) | EXACT stage, APPROX factor | `fw_filter.rs:76-80`, `render.rs:551-556` | VERIFIED stage, 0.8 EMPIRICAL | `tests_fw_ladder_golden.rs:93` | |
| Type 3 LP+HP (54/41; 52 with the filter on) | APPROX stand-in of the wrong kind | `cbin/synth_raw.rs:43-47` (3 -> Lp12) | ASSUMED | `synth_raw.rs` bit round trip only | exact stage `fw_stage3.rs` (peak / notch, [synth-filter-t3](synth-filter-t3.md)) is OFF (`--synth-stage3`) |
| Type 4 BP (24/18), 5 HP (14/11) | EXACT stage, APPROX factor | `fw_filter.rs:67-68` | VERIFIED stage, factors EMPIRICAL (no HP clip) | `tests_fw_filter_golden.rs:203` | |
| Filter off (137/86) | EXACT bypass, thinly tested | `render.rs:595-597` | untagged | `tests_envelope.rs:61` (legacy chain) | 135 of these are SAMPLES layers |
| Cutoff knob (table, morph) | APPROX in Hz | table `cbin/presets.rs:160`, path `render.rs:524-570`, `strip_map.rs:62-93` | table VERIFIED, display-Hz to word map ASSUMED | `tests_strip.rs:53` | oracle voice law (exp, 12 knobs/oct, display = 1.971 fc) only in opt-in `fw_filter_law` |
| Cutoff morph Wheel (94/54), A.T. (3/3) | EXACT at the ARM word | `engine/mix.rs:23-45`, `synth_morph.rs:76` | VERIFIED ARM run, DSP Hz interpolation ASSUMED | `tests_firmware_morph.rs:54,71` | |
| Resonance knob (high >= 0.5: 76/58) | EXACT position law, stored-knob link ASSUMED (G06 fixed: the `0.95` decode scale is removed) | `cbin/synth_preset.rs:455`, `render.rs:581-585`, `fw_filter_law.rs:48-57` | position law VERIFIED (128/128, knob injected into an idle harness); stored field equals that knob ASSUMED (no recalled program traced) | `cbin/synth_preset.rs` test `a_recalled_resonance_knob_reaches_the_firmware_table_position`, `fw_filter_law.rs:109` | before the fix knob 127 reached table position 121.6 and knob 64 reached 61.3; now 127.999 and 64.5 |
| Drive 0.33 / 0.67 / 1.0 (78, 21, 12 layers) | IGNORED (strip chain) | `synth_params.rs:100`, used only in the legacy ZDF branch `render.rs:605,640` | untagged | none | firmware drive byte does not move the stage record ([synth-env-oracle-trace](synth-env-oracle-trace.md) s84); its DSP effect was never traced |
| KB track 0..3 (249, 136, 170, 26 layers) | EXACT law, weakly pinned | `render.rs:524-529` | VERIFIED run (strip word 38, note 60) | `tests_envelope.rs:109` (legacy, inequality) | uses the raw key, not the octave-shifted one |
| Filter env amount (non-zero, 405 layers) | APPROX | `render.rs:531-537`, `synth/mod.rs:246` | EMPIRICAL (one clip, +/-1 octave) | none pins the default depth | oracle law 127 semitones (10.58 oct) is opt-in: clips score worse ([default-flip-audit](default-flip-audit.md) s1) |
| Filter env amount morph Wheel (21/15) | EXACT | `synth_morph.rs:103-125,217-226` | VERIFIED ARM run | `tests_firmware_morph.rs:39` | |
| Filter ADR knobs, Hold, velocity | APPROX tables, EXACT index and velocity | `strip_path.rs:100-122`, `fw_env_rates.rs:122`, `fw_velocity.rs:53` | index VERIFIED; tables STALE; velocity `G/128` VERIFIED 768/768 | `tests_fw_adr_law.rs:118`, `tests_fw_velocity.rs:60` | 104 of 129 indexes off by > 2 %, attack up to 2.56x fast |
| Amp attack / decay / release knobs | APPROX | `strip_path.rs:100-123`, `fw_env_rates.rs:122` | index VERIFIED, tables STALE | `tests_fw_adr_law.rs:118`, `fw_adr_chain.rs:159-189` | record stepping bit exact; settled tables VERIFIED (D237) stay opt-in |
| Amp Hold (479/262) | EXACT index | `strip_path.rs:101`, `synth_params.rs:120` | VERIFIED idx 64 | `strip_path.rs` hold test | |
| Amp finite Decay (102/66) | APPROX | `synth_params.rs:120`, `strip_path.rs:195` | untagged | `synth_params.rs` envelopes test | sustain is 0 or 1; the oracle chain stops at 0.5 ([synth-env-law](synth-env-law.md) s3, audibility ASSUMED) |
| Amp velocity 0..3 (232, 166, 157, 26 layers) | EXACT law, ASSUMED application | `render.rs:615-620`, `fw_velocity.rs:38` | VERIFIED 768/768; multiply ASSUMED | `tests_fw_velocity.rs:30`, `fw_velocity.rs:80` | attack scaling by velocity (`fw_adr_law`) is OFF |
| Osc env A / D / R, Amt (non-zero, 82 layers), Dst, Vel | APPROX | `render.rs:248-301`, `synth_params.rs:124-129` | decay 0.18 EMPIRICAL, rest untagged | `tests_envelope.rs:73,91` (legacy) | does not use the VERIFIED strip words 32..34 |
| Osc env to pitch (12/9) | APPROX | `render.rs:297-301` | ASSUMED +/-12 st at full | `tests_envelope.rs:73,140,179` | firmware law 48 st VERIFIED 47/47 rows, opt-in `osc_env_fw_pitch` |
| Osc env to Osc Ctrl (70/48) | APPROX, mostly IGNORED | `render.rs:277-284`, `:459-465` | ASSUMED +/-0.5 | none | acts on WAVE and FM only; ANALOG (26) and SAMPLES (4) ignore it |
| Osc env Amt morph (10/9) | UNREACHABLE | `engine/mix.rs:48-56`, `synth_morph.rs:226` | VERIFIED setter | `tests_firmware_morph.rs:118` | needs `--synth-osc-env-morph` |

### 4.5 LFO, vibrato, morph

| Parameter = value (n) | Class | Where | Tag | Test | Note |
|---|---|---|---|---|---|
| LFO shape Triangle (134), Saw / SawDown (5), Square (7), S/H (10) | EXACT set, S/H placeholder | `cbin/synth_preset.rs:466-472`, `render.rs:25-43` | VERIFIED OLED order | `tests_osc_lfo.rs:50` | S/H is a sin-hash, ASSUMED |
| LFO rate (table) | EXACT | `cbin/presets.rs:175`, `render.rs:19` | VERIFIED (OLED and audio, 2 %) | `tests_osc_lfo.rs:180,194` | free running, one global phase per layer, no key sync, no delay |
| LFO to Pitch (38/33) | EXACT depth curve | `render.rs:63-70`, `synth_tables.rs:86` | VERIFIED (`0x2ca2c0`) | `tests_osc_lfo.rs:69` | |
| LFO to Filter (52/38) | APPROX | `render.rs:51-61` | untagged (0.8 factor) | none | hardware sweeps at least +1.8 / -2.7 oct at Mod Amt 4.4 against about +/-0.6 here ([dsoundman-synth-lfo](dsoundman-synth-lfo.md) s4); oracle law 512 x depth x lfo semitones is opt-in |
| LFO to Osc Ctrl (66/50) | APPROX, mostly IGNORED | `render.rs:80-86,459`, `render_va.rs:67-70` | untagged | none | reaches WAVE (+/-0.5), FM (+/-0.4), PURE pulses only |
| LFO Master Clock (13/10) | IGNORED | decoded `synth_preset.rs:397`, `synth_params.rs:132-150` never reads it | untagged | `tests_perf.rs:280` (manual API) | spec s5 "lockable to Master Clock" holds only through the manual API |
| LFO rate / amount morph | EXACT sums | `synth_morph.rs:92-98,221-222` | VERIFIED sum, geometric Hz ASSUMED | `synth_morph.rs` tests | decode comments "engine has no slot" are stale |
| Vibrato ON (13/11), DLY (46/38) | APPROX | `render.rs:304-312`, `synth_preset.rs:141-175` | structure EMPIRICAL; delay list VERIFIED | `tests_osc_lfo.rs:31` | depth 92 cents at 10 from one amount (46 c at 5.0) |
| Vibrato WHL (33/22), A.T. (17/10) | APPROX (wired, G18 fixed) | `render.rs:313-315` reads `vibrato_ctrl`; writers `engine/vibrato_ctrl.rs` (wheel, aftertouch) and `engine/pedal_assign.rs:242` (pedal) | ASSUMED depth linear in `v / 127` | `engine/vibrato_ctrl.rs` tests, `foot_switch.rs:120` (pedal) | before the fix the mod wheel and aftertouch reached the morph matrix only, so depth stayed 0 |
| Vibrato rate | APPROX | `synth_preset.rs:530` | ASSUMED | none | firmware 61 steps, within 0.1 Hz |
| Level morph Wheel (39/23), A.T. (2/2) | EXACT | `engine/mix.rs:20,83-96` | VERIFIED ARM run | `mix.rs:173` | |
| Osc Ctrl, resonance morph | EXACT sum; resonance scale now the knob (G06) | `synth_morph.rs:106-112,216-221` | position law VERIFIED, stored field equals the knob and the morph unit ASSUMED | `synth_morph.rs:310` | shares the decode scale |

### 4.6 Voice, arpeggiator, routing, FX

| Parameter = value (n) | Class | Where | Tag | Test | Note |
|---|---|---|---|---|---|
| Polyphony 16 voices per layer (docs say 46) | APPROX | `synth/mod.rs:235`, `voice_alloc.rs:82-98` | untagged | `synth/mod.rs:699` (length only) | steal = quietest by amp env; no release-first rule although `ROADMAP.md:105` says so; no firmware evidence |
| Mono (48/34), Legato (36/25) | APPROX | `synth_params.rs:164-170`, `voice_alloc.rs:36-77` | untagged | `voice_alloc.rs:300` | ARM voice-mode logic not recovered |
| Priority LO (3/3), HI (11/9) | APPROX, mono only | `voice_alloc.rs:22-31,165-190` | EMPIRICAL (ns4decode map) | `voice_alloc.rs` priority test | |
| Glide (non-zero 52/37) | APPROX | `synth_params.rs:21,171-172` | ASSUMED scale and law | `voice_alloc.rs` glide test | generator not found (strip word 55 only) |
| Arp Up / Down / Up-Down (45 layers) | EXACT vs ARM replay of A:16 layers A, C only | `arp.rs:156,176`, `arp_pool.rs:65` | EMPIRICAL | `tests_arp_walk.rs:41,49` | no hardware clip |
| Arp RANDOM (4/3) | PLACEHOLDER | `arp.rs:125-137` | untagged | none | fixed-seed LCG, firmware algorithm not captured |
| Arp ZigZag (9/7), Poly (17/14), KB sync (2/2), range knots | APPROX | `arp_order.rs:19`, `arp.rs:63-78`, `perf.rs:329,366`, `arp_pool.rs:27-40` | ASSUMED / EMPIRICAL | `tests_pattern_edit.rs:156`, `tests_perf.rs:294` | span knots fitted on one program |
| Arp rate, pattern words, gate 2/3, ties, pan lanes | EXACT (ARM replay) | `arp_rate.rs:20-34`, `pattern.rs:90`, `arp_gate.rs:19-45` | VERIFIED | `tests_pattern_tie.rs:57,67`, `pattern.rs:208` | no hardware clip |
| Arp Master Clock (36/21) | APPROX | `synth_params_arp.rs:16,51-53`, `perf.rs:30-90` | EMPIRICAL | `tests_perf.rs:245` | tempo to ARM coupling open (OQ39) |
| Layer level `(v/127)^2` | EXACT | `engine/mix.rs:83-92` | VERIFIED (30 cases within 1e-6) | `mix.rs:173` | one clip supports it |
| Layer pan (non-zero 67/35) | IGNORED | `cbin/synth_preset.rs:46,796` | untagged | `preset_capture.rs:151` | 514 of 581 layers read 0: the field may not be a pan |
| Scene masks, KB zone, split | EXACT | `engine/routing.rs:62-80,173`, `zone_table.rs:22-70` | VERIFIED (ARM program load, all 384) | `tests_firmware_routing.rs:43,63,80,107` | `FirmwareOptions` turns exact routing on |
| SUSTPED bit (577 on / 4 off layers) | UNREACHABLE | `engine/pedals.rs:85`, `routing.rs:184`, `render_opts.rs:493` | bit VERIFIED | `tests_pedals.rs:74`, `tests/real_bank_sustped.rs` | engine default: CC64 never holds synth notes; firmware default on |
| Pitch Stick enable (20 off) and range (non-default 16 layers) | not decoded | `engine/pstick.rs:14`, `pedals.rs:91` | defaults VERIFIED | `tests_pedals.rs:147` | default range 2 semitones; ranges -12, -24 not modelled |
| KB Hold per layer (39 off) | not decoded | n/a | n/a | none | only matters with KB Hold on |
| Key velocity `g(vel)` (curve 6) | EXACT | `key_velocity.rs:13` | VERIFIED (127/127 ARM run) | `key_velocity.rs:55` | system velocity curve not modelled for synth |
| Note-off velocity, aftertouch to amp | IGNORED | `midi_dispatch.rs:75` | none | none | |
| FX: Mod 1 A-PAN, TREM, RM, A-WAH, WAH, PUMP; Mod 2 CHOR, VIBE, FLANG, PHAS, SPIN; Amp 1..6; EQ; Comp; Delay words | EXACT vs the SHARC oracle, not vs hardware | `fx/fw_mod1*.rs`, `fw_mod2.rs`, `fw_amp_stage.rs`, `fw_eq.rs`, `fw_compressor.rs`, `fw_delay_time.rs` | VERIFIED words and routines | `fx/tests_*_golden.rs` | Mod 2 on synth chains uses the piano unit's words (ASSUMED); hardware clips only for CHOR, PUMP, A:25 |
| FX: Reverb (all 6 types, 524 layer uses), Amp LP24 / HP24, ENS, delay MST CLK / analog / ping-pong | APPROX | `fx/reverb.rs`, `fx/amp_eq.rs`, `fx/fw_ens.rs`, `firmware_fx.rs:169` | firmware ports VERIFIED vs oracle but OFF by owner veto; topologies ASSUMED | `fx/tests_fw_rvb_golden.rs` | separate FX audit ([fx-vs-oracle](fx-vs-oracle.md), [emulation-coverage](emulation-coverage.md)) |


## 5. Ranked gaps

Programs and layers are from the bank (predicates in `crates/nord-tools/src/synth_usage/gaps.rs`; a gap counts a program once, however many of its layers it touches). Gaps overlap: one layer can sit in several rows, so scores are not additive. 34 gaps were scored; the top 20 have a bean each, `docs/research/synth-fast-engine-audit.md` section 7 lists the rest.

| Rank | Gap | What | Programs | Layers | Audibility | Score |
|---|---|---|---|---|---|---|
| 1 | G19 | Synth SUSTPED program bit ignored: CC64 never holds synth notes | 288 | 577 | 3 | 864 |
| 2 | G07 | Cutoff unit, per-wave row and per-type factors are fitted, not firmware | 233 | 444 | 3 | 699 |
| 3 | G01 | SAMPLES velocity layers ignored (first zone covering the key always plays) (**fixed**, see section 10) | 119 | 215 | 5 | 595 |
| 4 | G08 | Envelope rate tables are the stale sweep (up to 2.5x off) | 289 | 581 | 2 | 578 |
| 5 | G10 | Filter envelope depth: 8 octaves model against the 127 semitone firmware law | 190 | 345 | 3 | 570 |
| 6 | G31 | Per-layer FX chain: engine reverb FDN and Mod 2 / amp stand-ins by default | 265 | 524 | 2 | 530 |
| 7 | G02 | Unison knob ignored on firmware-stage ANALOG waves | 95 | 127 | 4 | 380 |
| 8 | G21 | Polyphony 16 per layer and quietest-voice stealing have no firmware evidence | 275 | 533 | 1 | 275 |
| 9 | G14 | Osc Ctrl to stage shape word only checked at the idle word | 128 | 183 | 2 | 256 |
| 10 | G30 | Filter Drive is decoded but plays nothing on the strip chain | 80 | 110 | 3 | 240 |
| 11 | G27 | SAMPLES pitch: 12-TET from the zone root, firmware zone key and tune unknown | 119 | 215 | 2 | 238 |
| 12 | G34 | LFO scope: one free-running phase per layer, no key sync or delay | 109 | 156 | 2 | 218 |
| 13 | G05 | Filter type LP+HP (raw 3) plays as LP12 | 40 | 52 | 5 | 200 |
| 14 | G09 | Amp envelope has no 0.5 stop level: finite Decay falls to silence | 66 | 102 | 3 | 198 |
| 15 | G26 | SAMPLES loops: loop points and crossfade unverified, no release samples | 97 | 160 | 2 | 194 |
| 16 | G24 | Mono, legato and voice priority semantics unverified | 60 | 86 | 3 | 180 |
| 17 | G12 | LFO to Osc Ctrl does not reach stage, SHAPE, SUPER or SAMPLES oscillators | 44 | 55 | 4 | 176 |
| 18 | G06 | Resonance knob scaled by 0.95: peak Q several times too low at high settings (**fixed**, see section 10) | 56 | 74 | 3 | 168 |
| 19 | G03 | Unison level 3 to 6 dB low on the VA and WAVE paths | 36 | 45 | 4 | 144 |
| 20 | G04 | Unison ignored on SAMPLES and FM layers | 33 | 46 | 4 | 132 |
| 21 | G16 | FM ratio, feedback and sub oscillator are placeholders | 25 | 38 | 5 | 125 |
| 22 | G18 | Vibrato WHL and A.T. are not wired to the controllers (**fixed**, see section 10) | 31 | 50 | 4 | 124 |
| 23 | G23 | Glide law and scale are assumed | 37 | 52 | 3 | 111 |
| 24 | G13 | Osc envelope to Osc Ctrl does not reach ANALOG or SAMPLES oscillators | 27 | 30 | 4 | 108 |
| 25 | G11 | LFO to cutoff depth about 3x too shallow (0.8 factor) | 26 | 34 | 4 | 104 |
| 26 | G17 | ANALOG waves with a stand-in oscillator (sine, triangle, pulses, sub, sync 0, shape saw) | 34 | 44 | 3 | 102 |
| 27 | G33 | Layer pan field decoded but unused | 35 | 67 | 2 | 70 |
| 28 | G20 | Master Clock sync: LFO ignores it, arpeggiator tempo coupling open (OQ39) | 22 | 38 | 3 | 66 |
| 29 | G15 | WAVE oscillators play a synthetic 64-table bank | 12 | 14 | 5 | 60 |
| 30 | G22 | Arpeggiator RANDOM, ZIGZAG, Poly and KB sync are native assumptions | 18 | 23 | 3 | 54 |
| 31 | G32 | Pitch Stick enable and range of the program are not decoded | 21 | 36 | 2 | 42 |
| 32 | G29 | Osc envelope to pitch depth: 12 semitone default against the 48 semitone firmware law | 9 | 12 | 4 | 36 |
| 33 | G25 | SAMPLES Natural / No Dyn / Fast Atk option (kSmpDynamic) not decoded | 10 | 18 | 3 | 30 |
| 34 | G28 | SAMPLES ignore fine and coarse tune | 2 | 4 | 3 | 6 |

Caveat on the population-driven rows: G19, G21, G27 and G34 count the layers that *use* the feature (577 of 581 layers carry the SUSTPED bit because it is the firmware default; every SAMPLES layer is in G27), not layers where a difference was heard. Their audibility scores are ASSUMED judgements (G19: only when CC64 is used; G21: only past 16 voices) and the formula favours them for their population. Read their rank as 'cheap to settle and widely used', not as 'most wrong'.

Reading the table: the formula favours broad, moderately audible items (G19, G07, G08, G10) over narrow, certain ones. The certain, high-audibility items with few programs sit lower and are the cheapest to settle: G15 WAVE bank (12 programs), G16 FM (25), G18 vibrato WHL / A.T. (31), G29 osc envelope to pitch depth (9), G11 LFO to cutoff depth (26), G13 osc envelope to Osc Ctrl (27). G21 ranks 8th only through its population (audibility 1).

### 5.1 Audibility reasons and current state of the top 20

| Gap | Why this audibility | What the engine does now |
|---|---|---|
| G19 | Audible whenever CC64 is used with a synth layer, which is common on pads layered with a piano; silent in a render without the pedal. | The SUSTPED bit is decoded (`cbin/synth_sustain.rs`, 577 of 581 sounding layers set it, the firmware default is on) but `synth_sustain_pedal` and `Stage4Engine::synth_sustain_program` default off (`render_opts.rs:493`, `engine/mod.rs:282`), so CC64 never holds a synth note. Opt-in path tested (`engine/tests_pedals.rs:74`, `tests/real_bank_sustped.rs`). |
| G07 | A brightness error of the whole filter section on 233 programs; the size per program is unknown (fits agree to a few dB on 15 clips), hence 3. | Default cutoff = display Hz x per-wave P row x per-type factor (LP12 1.4, LP24 1.0, LP M 0.8, BP 1.4, HP 1.0; SUPER + LP24 x 4.4), all EMPIRICAL on 1 to 5 clips each (`synth/p_type.rs:18-43`, `p_table.rs:260-304`). The oracle voice law has no per-type factor and an open stage-rate unit (F against 2F) ([synth-cutoff-voice-law](synth-cutoff-voice-law.md), [synth-filter-type-corners](synth-filter-type-corners.md)). |
| G01 | Every factory multisample is velocity layered (198 layers have 2 layers, 17 have 3 or more), so a played note always uses the first matching layer whatever the velocity. | `SynthSampleSound` drops `vel_low` / `vel_high` (`synth_sample.rs:104-135`); `zone_for_note` picks the first zone covering the key (`synth_sample.rs:138-153`). No test. |
| G08 | Attack, decay and release times are off by up to 2.5x at some knob values; heard as timing, but the settled tables alone made 7 to 8 of 17 clips worse, so the true error is not isolated. | Knob index and record stepping are VERIFIED, the default tables are the stale sweep (`synth/fw_env_rates.rs:122`; 104 of 129 indexes off by more than 2 %). The settled tables are VERIFIED (D237, `synth-env-pass-period.md`) and opt-in (`--synth-settled-rates`). |
| G10 | The filter envelope sweeps most factory sounds (345 layers with a non-zero amount); a depth error changes the tone of the attack on a whole class of programs. | Default: `2^(amount x 8 x level)` octaves (`render.rs:531-537`, EMPIRICAL, one clip +/-1 octave). Firmware: 127 semitones (10.58 octaves) in the cutoff index sum, VERIFIED at the oracle, opt-in `--synth-fw-env-law` because the clips score worse ([default-flip-audit](default-flip-audit.md) s1, [synth-0x2f-filter-env-adr](synth-0x2f-filter-env-adr.md)). |
| G31 | Reverb is on in 265 of the synth programs, so any reverb mismatch is heard in most presets; the per-unit size is unknown, and the FX are audited elsewhere, hence 2. | Reverb, Amp LP24 / HP24, Ensemble and the delay modes are engine models by default; the firmware reverb ports are VERIFIED against the oracle but off by owner veto; Mod 2 on synth chains borrows the piano unit's words (`fx/firmware_fx.rs:169`, [effects-and-routing](../specs/effects-and-routing.md)). |
| G02 | The Unison knob is the main fattening control of leads and pads; on SUPER, MULTI, SHAPE and SYNC waves it does nothing (127 layers). | The stage branch (`render.rs:361`) runs before the unison branch (`render.rs:366`); stage waves play their fixed P-word unison. The kOscUnison to stage-word mapping is not captured ([synth-unison-level](synth-unison-level.md) follow-up 2, OQ22). |
| G21 | Only heard when more than 16 voices of one layer are active (long releases with the pedal, big chords); there is no evidence either way. | 16 voices per layer, 3 pools (docs say 46; `synth/mod.rs:235`), steal the quietest amp envelope, no release-first rule (`voice_alloc.rs:82-98`, untagged, no steal test). Unison costs no voices. |
| G14 | Osc Ctrl is non-zero on 183 ANALOG layers; the stage cores are exact but the knob to shape-word link is only verified at the idle word, so the timbre can be wrong at any non-zero knob. | `shape word = Osc Ctrl` is EMPIRICAL on two SHAPE programs; SHAPE SINE, SHAPE 3 / 4, SYNC, SUB use it unverified (`fw_stages/mod.rs:140-190`); 9 waves ignore Osc Ctrl. |
| G30 | 110 layers set Drive 1 to 3; whatever Drive does in the firmware (level, saturation) is absent. | `filter_drive` is decoded (`cbin/synth_preset.rs:418`) and only used by the legacy ZDF branch (`render.rs:605,640`); the strip chain ignores it. The drive byte does not move the stage record ([synth-env-oracle-trace](synth-env-oracle-trace.md)); its DSP effect was never traced. |
| G27 | The pitch law is plain 12-TET from the zone root; the ARM feeds a per-zone key and tune (about +3.7 semitones on the first zones) that the engine does not model, but no recording shows an audible detune. | `voice_alloc.rs:100-115` (ASSUMED, `tests_sample_pitch.rs:26`); `--sample-pitch fw` (VERIFIED law, ASSUMED entry `e`) is off; the kernel key ignores Octave Shift. |
| G34 | 109 programs use an LFO; behaviour at note-on (key sync, per-voice phase, fade) is unverified, audible mainly on slow LFOs and S/H. | One free-running phase per layer, no key sync, no delay (`render.rs:19-20`); S/H is a sin-hash (ASSUMED). |
| G05 | A different filter kind (the firmware stage is a peak / notch, not a 12 dB low pass) on 40 programs; the type is the front-panel LP+HP position. | Raw type 3 decodes as LP12 (`cbin/synth_raw.rs:43-47`, ASSUMED); the exact stage `fw_stage3.rs` is VERIFIED against the oracle but off (`--synth-stage3`, `tests_fw_stage3_golden.rs`). 52 sounding layers use it with the filter on. |
| G09 | 102 layers have a finite Decay; whether the note stops at 0.5 or at silence is heard on every held note of those programs, but the hardware behaviour is not confirmed. | `sustain_level` is 0 or 1 (`synth_params.rs:120`); the oracle record chain stops at 0.5 (VERIFIED chain, audibility ASSUMED, [synth-env-law](synth-env-law.md) s3); opt-in `--synth-fw-adr-law`. |
| G26 | 160 sample layers loop; wrong loop points or no cross-fade would be heard as a click or a timbre change in the sustain; unverified rather than known wrong. | Loop end = stroke end, no cross-fade for `.nsmp4` (`sample_osc.rs:61-110`, `synth_sample.rs:129,140`), no release sample code ([synth-sample-kernel-rule](synth-sample-kernel-rule.md) s4). |
| G24 | 86 layers use Mono, Legato or a priority; the retrigger and glide rules are plausible but unverified. | `mono = mono or legato`, constant-rate glide, priority only in mono (`synth_params.rs:164-170`, `voice_alloc.rs:22-77`, untagged); the ARM voice-mode logic was not recovered ([synth-voice-control](synth-voice-control.md)). |
| G12 | LFO to Osc Ctrl is a common sweep on SHAPE and SUPER leads (55 layers) and has no effect there. | Reaches WAVE (+/-0.5), FM (+/-0.4) and PURE pulses only (`render.rs:80-86,459`, `render_va.rs:67-70`); stage oscillators never read it. |
| G06 | Maximum resonance Q is several times too low on 56 programs with a knob at 64 or more; the fix needs no hardware, which makes it cheap. | The decode multiplies the knob by 0.95 (`cbin/synth_preset.rs:455`, covered only by the blanket 'scales ASSUMED'), then `fw_filter_law.rs:48` maps to table position 64 + 128 (r - 0.5): knob 127 reaches 121.6 instead of 127.999, knob 64 reaches 61.3 instead of 64.5. The oracle test feeds `knob / 127` and skips the decode. |
| G03 | Native unison is 3 to 6 dB low per channel on the VA and WAVE paths (36 programs). | Level `1 / sqrt(N)` (`render.rs:118-131`, EMPIRICAL); the firmware weights `0.92388 / 0.38268` are VERIFIED words (`--synth-unison-weights`, D178) and stay off until the SHAPE / MULTI / SUPER rows are refit (D194). |
| G04 | Unison on a SAMPLES or FM layer (46 layers) is silently dropped. | `render.rs:453-496`; the doc says 'unmodelled'; the firmware has a detune set for samples that is not captured. |

## 6. What a fix needs (top 20)

Beans (parent `ns4-lle1`): G19 `ns4-zyx9`, G07 `ns4-dowg`, G01 `ns4-5m4r`, G08 `ns4-xc7h`, G10 `ns4-o000`, G31 `ns4-vkfv`, G02 `ns4-om1b`, G21 `ns4-jlyy`, G14 `ns4-qtoo`, G30 `ns4-96r4`, G27 `ns4-xndm`, G34 `ns4-ofef`, G05 `ns4-gxha`, G09 `ns4-zasz`, G26 `ns4-9xuk`, G24 `ns4-cog8`, G12 `ns4-n9ny`, G06 `ns4-80z4`, G03 `ns4-dxud`, G04 `ns4-9z13`.

"LLE trace" means a trace that becomes possible once the SY1SY2 and SMP chips are driven offline (the work of `ns4-lle1`); the ORG, PNO and FX chips and the ARM0 harness already run. Where the trace column says none, the fact is in data that exists.

| Gap | Spec / firmware fact to find | LLE trace (once SY1SY2 and SMP are driven) | Hardware recording | Engine change |
|---|---|---|---|---|
| G19 | Which ARM routine consumes `pedals.sustped[4..7]` and what the hold does to the SY voice (release gate deferred, envelope state): untraced ([synth-sustped](synth-sustped.md) s4). | ARM0 harness: recall a factory program with a synth layer, send CC64 down, key on, key off, CC64 up; read the SY gate and release words (needs SY driven offline). | One pad program, note held and released with CC64 down, then pedal up: release start time. | Default `synth_sustain_pedal` to the program bit once the hold semantics are confirmed (owner approval, as for every default flip). |
| G07 | The stage-rate unit (`UNIT_2F` is ASSUMED, `fw_filter_law.rs:43`) and whether the per-type factors are an artefact of the envelope-to-cutoff path (the settled tables alone score worse, [synth-validation](synth-validation.md) s7). | SY filter chain trace of a sounding voice per filter type at fixed knob values (corner and gain per type), once SY1SY2 is driven. | White noise (or a flat sample) through each filter type at 3 cutoff knobs: corner frequency and slope ([synth-hardware-sweep-plan](synth-hardware-sweep-plan.md)). | Replace the fitted factors by the firmware law behind `--synth-fw-filter`, then flip the default after the hold-out clips. |
| G01 | The firmware selection rule: velocity thresholds per zone, any cross-fade between layers, and whether `SmpDynamic` (Natural / No Dyn) changes it. The ARM sample loader `0xC01D710C` and the voice update `0xC01E00AC` are already runnable ([synth-sample-kernel-rule](synth-sample-kernel-rule.md)). | ARM0 harness note-on of a velocity-layered sample at velocities 20, 64, 110: which stroke id and address the voice record carries; SY / SMP trace of the sample page read. | The same key at three velocities on one layered program (for example a strings ensemble program), recorded. | Carry the velocity range into `LoadedSynthSample`, choose the zone with `SampleZone::matches`, test with a synthetic two-layer fixture. |
| G08 | Why the settled tables score worse: the envelope to cutoff path (G10) and the level link (`ns4-lvl1`) hide the error. | None beyond what exists; a SY trace of the envelope record under velocity would close the level link. | Attack and release times of an amp-only patch at 4 knob values, to separate the table from the cutoff path. | Flip `synth_settled_rates` after G10 is fixed. |
| G10 | Which part of the envelope to cutoff chain (sustain 0.5, rates, knob law, display-to-word map) makes the verified law sound wrong. | SY trace of the cutoff word of a sounding voice through a full envelope at Env Amt 2, 5, 10. | Filter sweep of a saw at three Env Amt values with fixed decay, spectrogram. | Make the firmware law the default together with G08 and G09 after the clips improve. |
| G31 | Owner decision on the reverb ports and the Mod 2 per-layer words; both are tracked in the FX notes. | FX chip is already driven (`fx-oracle-live.md`); a Mod 2 run with the synth layer's own words. | Existing clips cover CHOR, PUMP, A:25 only: reverb type 3 and 4 (the commonest, 213 and 202 layers) need a recording. | Out of this audit: see the FX notes; listed here only for the population weight. |
| G02 | How the ARM turns `kOscUnison` into the stage P-block words (voice ratios and weights `a`, `b`) for each stage family. | ORG core 2 stage run with `kOscUnison` 0..3 on SUPER 0, MULTI 1, SHAPE 0: the P-block words per voice. | Unison 0 / 1 / 2 / 3 on Super Saw and on a SHAPE wave, level and spectrum. | Feed the stage with the captured unison words; keep the VA path as is. |
| G21 | The firmware voice count, the pool split between layers, and the steal order. | SY / SMP trace of 20 note-ons on one layer: which record is reused ([sy-live-chip](sy-live-chip.md) lists it as open). | Hold 20 notes on a pad and listen for the dropped one. | Set the pool size and policy from the trace; add the steal test that is missing today. |
| G14 | The ARM writer of the P-block shape words and its dependence on `kOscCtrl` per stage (OQ22). | ORG trace with `kOscCtrl` swept 0..127 per stage family. | Osc Ctrl sweep on SHAPE SINE 0 and SYNC 2, recorded. | Replace `shape = ctrl` by the captured word law per stage. |
| G30 | Where `kFltDrive` lands (strip word, filter stage input gain or a separate saturator). | SY filter stage run with drive 0..3 at fixed input. | Saw through a closed LP24 at Drive 0 and 3: level and harmonics. | Add the drive stage per the trace; test against the recorded words. |
| G27 | Source of `[zone + 0x60]` and `[zone + 0x10]` in the sample map; writer of the pitch entry `e` (OQ22, eight hunts without result). | SMP / SY trace of the per-voice step word for 5 keys of one multisample. | A sustained sample at A4 against a tuner. | Take the step from the traced word (`sinc/step_join.rs`), make the kernel key include Octave Shift. |
| G34 | LFO state per voice or per layer in the firmware stage and its phase reset. | PNO core 1 LFO words ([dsoundman-synth-lfo](dsoundman-synth-lfo.md) s6): rate words at two note-ons. | A 0.5 Hz triangle on pitch, two notes 0.7 s apart. | Per-voice phase if the firmware has it; real S/H. |
| G05 | How cutoff and resonance map to the stage parameters, and the level of the type ([synth-filter-t3](synth-filter-t3.md)). | SY filter trace for type 3 at 3 cutoff and 3 resonance values. | LP+HP program (for example the factory programs that use it) against the emulator with `--synth-stage3`. | Make the stage the default for type 3 after the level and parameter map are fixed. |
| G09 | Whether the output stage maps the 0.5 stop to full silence. | SY amp-gain word over a 10 s held note with finite Decay. | Hold a note 10 s on an ADR patch with Decay 3 s, measure the level at 6 s. | Adopt the settled law with G08 and G10. |
| G26 | The loop words the SY reads and the release behaviour of a looped sample. | SMP / SY trace of a 6 s held looped sample: read pointer wrap and any cross-fade. | A held looped sample, 6 s, spectrogram. | Honour the traced loop and release rules. |
| G24 | ARM voice-mode handling: retrigger, envelope state and priority in mono and legato. | ARM0 harness: overlapping note sequences with `kVoiceMode` 1, 2 and `kVoicePrio` 0..2. | Legato run of three overlapping notes with a slow attack. | Rewrite the rules from the trace. |
| G12 | Which strip word the LFO adds to for Osc Ctrl and whether it enters the stage shape word. | ORG stage trace with LFO to Osc Ctrl at depth 5. | LFO on SHAPE SINE 0, 1 Hz, depth 5. | Modulate the stage control with the LFO per the traced sum. |
| G06 | Whether the stored value is the knob (then drop 0.95) or something else; can be settled from the ARM word of a recalled program (`tools/arm_*`). | None needed. | Peak height at knob 100 and 127 on one LP24 patch (optional confirmation). | Remove or justify the 0.95 factor; add a test through the decode path; revisit the morph inverse (`synth_morph.rs:218`). |
| G03 | Phase-averaged oracle level for the unison lane mix. | ORG trace with the weights words on a PURE saw. | Unison 0..3 level on a saw, one note. | Flip `synth_unison_weights` after the row refit. |
| G04 | What `kOscUnison` does for SAMPLES and FM voices in the SY image. | SY trace with Unison 1..3 on a SAMPLES and on an FM layer. | Unison 3 on a strings sample. | Render the detuned partner voices for those modes per the trace. |

## 7. The other 14 gaps

| Gap | What | Programs / layers | Audibility | Note |
|---|---|---|---|---|
| G16 | FM ratio, feedback and sub oscillator are placeholders | 25 / 38 | 5 | Wrong kind of sound. Needs the firmware partial table (`bank0_CODE@0x2D82A8`) and the FM voice wiring; the verified stages `fw_fm/` exist and are unreachable. |
| G18 | Vibrato WHL and A.T. are not wired to the controllers | 31 / 50 | 4 | **Fixed** (section 10): `engine/vibrato_ctrl.rs` routes the mod wheel and aftertouch to `vibrato_ctrl`. Open: the depth scale (linear, ASSUMED). |
| G23 | Glide law and scale are assumed | 37 / 52 | 3 | Glide generator not found (strip word 55 only). |
| G13 | Osc envelope to Osc Ctrl does not reach ANALOG or SAMPLES oscillators | 27 / 30 | 4 | Osc envelope target Osc Ctrl is dead on ANALOG and SAMPLES; same fix family as G12. |
| G11 | LFO to cutoff depth about 3x too shallow (0.8 factor) | 26 / 34 | 4 | Hardware needs at least +1.8 / -2.7 octave at Mod Amt 4.4 against about +/-0.6; opt-in oracle law exists (`--synth-fw-env-law`). |
| G17 | ANALOG waves with a stand-in oscillator (sine, triangle, pulses, sub, sync 0, shape saw) | 34 / 44 | 3 | Stand-in oscillators: PURE sine and triangle, PURE pulses, SHAPE saw, SYNC pulse 33. Needs the stages `0x120CD0`, `0x121183`, `0x121B99`, `0x12169D` modelled. |
| G33 | Layer pan field decoded but unused | 35 / 67 | 2 | 514 of 581 layers read 0, so the field may not be a pan; find the ARM consumer first. |
| G20 | Master Clock sync: LFO ignores it, arpeggiator tempo coupling open (OQ39) | 22 / 38 | 3 | LFO clock sync is decoded and dropped; arpeggiator coupling is OQ39. |
| G15 | WAVE oscillators play a synthetic 64-table bank | 12 / 14 | 5 | Wrong kind of sound on 12 programs; needs the firmware wave tables (runtime loading only, D128) and the id mapping of `--synth-wave-bank`. |
| G22 | Arpeggiator RANDOM, ZIGZAG, Poly and KB sync are native assumptions | 18 / 23 | 3 | RANDOM, ZIGZAG, Poly, KB sync: no ARM capture. |
| G32 | Pitch Stick enable and range of the program are not decoded | 21 / 36 | 2 | Pitch Stick enable and range are program fields that no decoder reads. |
| G29 | Osc envelope to pitch depth: 12 semitone default against the 48 semitone firmware law | 9 / 12 | 4 | 12 semitone default against 48 st (VERIFIED, opt-in `osc_env_fw_pitch`). |
| G25 | SAMPLES Natural / No Dyn / Fast Atk option (kSmpDynamic) not decoded | 10 / 18 | 3 | `kSmpDynamic` (sound `+125`) is non-zero on 18 sample layers; decode it and find its effect on zone choice and attack. |
| G28 | SAMPLES ignore fine and coarse tune | 2 / 4 | 3 | Fine and coarse tune are ignored for SAMPLES; 2 programs. |

## 8. Implications

- **The default synth is closer to the firmware than the coverage table says.** Section 4.1 shows firmware stage cores (equal to the SHARC oracle) for 33 of the 45 ANALOG waves, covering all MULTI, SUPER, SYNC 1 to 3 and 6 to 8 (SYNC 4 and 5 run the stage on the idle pulse word, a placeholder), SHAPE SINE 0 to 5, MISC, SHAPE 2 to 4. `program-coverage.md` still lists SHAPE SINE and SYNC as unmodelled; `cbin/synth_osc.rs:33`, `synth/mod.rs:324`, `render.rs:174`, `strip_path.rs:1`, the decode comments at `synth_preset.rs:87-93` and `synth-engine.md` s4.2 / s4.3 still describe the stage path as opt-in or the morphs as slot-less. These are doc and comment fixes, outside this PR.
- **The oscillator cores are exact; what surrounds them is not.** Every EXACT\* row has a fitted level row, an assumed P block or an Osc Ctrl link that was only checked at the idle word. The biggest default-path errors by population are not oscillators: the filter section is fitted (G07, G10), the envelope tables are stale (G08), the sample engine ignores velocity layering (G01), and Unison does nothing on 127 stage layers (G02).
- **Two cheap, no-hardware fixes were found.** G06 (the `0.95` resonance scale; the oracle test skips the decode) and G18 (vibrato WHL / A.T. never read the wheel or aftertouch) are code-only, with the facts already in the repository.
- **Two defaults differ from the firmware in a way a render does not show.** G19 (synth sustain pedal) and G18 only matter when a controller is used, so the factory sweeps and `render_hash` cannot see them.
- **Evidence is thin where the count is large.** The factory set has no per-program hardware reference (TD-11); the 17 clips cover 15 programs. Gaps G07, G08, G10 need the SY filter and envelope words of a sounding voice, which is exactly what driving SY1SY2 offline gives.
- **Two code defects in opt-in paths were noted by reading, not by running:** the WAVE bank passes the flat category index where the registry is keyed by firmware id (`fw_wave.rs`), and the sample kernel key excludes Octave Shift (`render.rs:467-476`, spec s7 says it is included).

## 9. Follow-ups

- Take the G01, G02, G19 and G24 ARM-harness traces now (they need only ARM0), and the G07 / G10 / G08 / G26 / G27 / G21 traces first when SY1SY2 and SMP are driven offline.
- Record the hardware clips listed in section 6, one per gap, starting with a velocity-layered sample (G01) and Unison on a Super Saw (G02).
- Fix the stale statements listed in section 8 (coverage table, spec s4.2 / s4.3, comments).
- Regenerate this note after each fix: `synth_usage` prints the same counts from the bank, and the gap predicates stay in `synth_usage/gaps.rs` (edit them with the engine).
- Open questions touched: OQ7 (scales), OQ22 (SAMPLES, P block), OQ39 (arpeggiator clock), OQ43 (Gate); none is answered by this audit.

Data: derived counts only; regenerate with `cargo run --release -p nord-tools --bin synth_usage -- <backup.ns4b> --md --out target/synth-usage.md`.

## 10. Fixes since this audit

| Gap | Status | Evidence | Remaining |
|---|---|---|---|
| G18 | Fixed: `Stage4Engine::sync_vibrato_controllers` (`engine/vibrato_ctrl.rs`) copies the mod wheel (`VibMode WHL`) or channel aftertouch (`A.T.`) to `vibrato_ctrl` once per frame; the pedal mode keeps its writer | `engine/vibrato_ctrl.rs` tests: wheel at 0 renders bit-identical to vibrato off, wheel 127 and aftertouch 127 bend the pitch, the wheel does not drive `A.T.`, ON mode ignores the wheel | depth is linear in `v / 127` (ASSUMED); a recording of the wheel at 0, 64, 127 on one `WHL` program would confirm the map and whether the firmware weight `v / 128` applies (`morph.rs:42`) |
| G06 | Fixed: `cbin/synth_preset.rs` decodes the stored knob as `knob / 127` (was `x 0.95`), `pack`, `synth_morph.rs` (base, write, inverse) and `synth_usage/facts.rs` use the same scale | `cbin/synth_preset.rs` tests `resonance_decodes_as_the_knob_over_127_and_packs_back` (bit identical round trip for 6 knobs) and `a_recalled_resonance_knob_reaches_the_firmware_table_position` (position `128 knob / 127`; 120 / 121.6 before); `synth/tests_resonance.rs` (finite output at resonance 1.0 on all five filter types); `synth_morph.rs` tests | the filter at position 127 has a far higher and narrower peak than at 121.6 (LP24, cutoff 1 kHz: 124 against 17 at 1 kHz, passband at 100 Hz 0.03 against 0.12, impulse response magnitudes); the Q the hardware produces at the top of the knob is not captured, so a recording at knob 100 and 127 on one LP24 patch is still needed; the D223 clip fits used the old scale and were not re-scored (OQ46) |
| G01 | Fixed (approximate; `SmpDynamic`, 18 layers non-zero, is not decoded and does not alter the choice): `SynthSampleSound::zone_for(note, velocity)` selects the layer whose velocity range covers the key velocity; `LoadedSynthSample` now carries `vel_low` / `vel_high` from the `.nsmp4` map | `synth_sample.rs` tests (layer edge 64 / 65, velocity gap, nearest root with a velocity match), `synth/tests_sample_velocity.rs` (voice zone index, level step across the edge), `sample_osc.rs` (ranges carried by `from_nsmp4_bytes`); each fails with the velocity test removed | firmware rule for the hard edge versus a cross-fade, the velocity curve before the test, and `SmpDynamic` need the ARM0 note-on at velocities 20, 64, 110 of section 6; no per-layer level match was applied (strokes carry their own gain) |

## Update 2026-12-23

G02: opt-in `--synth-stage-unison` feeds the captured unison words to the stage waves ([synth-stage-unison](synth-stage-unison.md)); the hardware clips are still wanted.
