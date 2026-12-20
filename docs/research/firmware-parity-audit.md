# Firmware parity audit: which default-path differences still move the audio, ranked

- **Checked:** 2026-12-18 (`main` @ `c23ed7312`; open PRs #943 to #947 read by title only)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (384 `.ns4p`), `crates/nord-tools/src/bin/fw_parity_sweep.rs` (new, release build, `cargo +1.100.0`), `crates/nord-tools/src/parity_variants.rs` (the flag table), `tools/fw_parity_audit.py` (aggregation), `tools/emu_vs_hw.py` with the cached hardware slices and note events of six Part A clips (`/tmp`-style work dirs of earlier sessions; the video itself was not needed). Repo files read: [firmware-flag-audit](firmware-flag-audit.md), [default-flip-audit](default-flip-audit.md), [assumed-constants-audit](assumed-constants-audit.md), [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md), [organ-level-per-engine](organ-level-per-engine.md), [synth-validation](synth-validation.md), `render_opts.rs` (`FirmwareOptions::default()` against `firmware_all()`), `fx/firmware_fx.rs`. Data: [firmware-parity-audit.json](data/firmware-parity-audit.json) (table), [firmware-parity-audit-programs.csv](data/firmware-parity-audit-programs.csv) (every program a flag moves), [firmware-parity-audit-provenance-by-file.csv](data/firmware-parity-audit-provenance-by-file.csv). No firmware bytes, audio or sample content is committed (D20, D128); every number is a derived statistic.
- **Question:** Which behaviours of the default render path of `nord-core` still differ from the Nord Stage 4 v1.66 firmware, or from the hardware, in a way that changes the audio, and how many factory programs does each one move?

Tags follow `.agents/rules/provenance-in-code.md`. This note changes no default (D22); fixes are follow-up beans.

## 1. Short answer

1. **Seven things matter beyond a few programs.** In order of how many of the 384 factory programs they move by more than 3 dB RMS or 500 Hz centroid: piano level path (`--piano-slew-fw`, 140 programs, about -14.5 dB), synth filter gain and oracle P rows (78 and 67, about +2.6 dB), FX defaults from the ARM table (55), organ level `K` (23 of 44 organ programs, -6.8 dB), the ARM ADR law (21), organ tone banks (17) and FM operators (16). Table in section 3.
2. **Not a flag, and the largest objective defect: the default render depends on the host sample rate.** At 96 kHz, 24 programs change by more than 3 dB or 500 Hz against the same program at 48 kHz (145 by more than 1 dB or 250 Hz); at 44.1 kHz 1 does (10). Largest: J3 Soul Lead +10.7 dB, Dramatic Opening +9.2 dB, Classic Wah Clav -7.4 dB. Attribution in section 5: 13 of the 24 vanish with the pre-D173 FX ports, 18 with `--legacy-all` (3 others appear under it). The hardware has one rate, so no clip is needed to call this a defect.
3. **Two big level questions have two hardware-faithful answers that disagree.** The firmware-faithful piano path (`--piano-slew-fw`) is 8.1 dB under the Velvet clip, the default is 8.5 dB over it. The firmware-faithful organ chain (`--organ-level chain`) is 13.4 dB under the B3 clip, the default is 2.8 dB under it, while the LLE lane says the default is 12 to 14 dB hot. The missing term lies between the DSP lane and the clip, so neither flips on evidence (OQ20, OQ24, [organ-level-per-engine](organ-level-per-engine.md)).
4. **Several flags are dead under the default chain** (zero programs move): `--filter-engine firmware` (the strip chain already runs the firmware filter, `synth/render.rs:601`), `--organ-level firmware`, `--synth-res-smooth` (measured as an opt-in; main made it the default after the sweep, the variant is now `--legacy-synth-res-smooth` and was not re-measured), `--farfisa-processor on`, `--fx-idle-skip`, `--pump-clock-law` and `--synth-sustain-pedal` in this sweep (the last three need a master clock, a perf scenario or a pedal event the sweep does not send). The GUI/CLI labels of the first three may overstate what they do. `--b3-tail on` is not in this list: the organ constructor already starts with the tail on, so `on` compares the default with itself; the audited control is `--b3-tail off` (variant `b3_tail_off`).
5. **No NaN, no Inf, no panic, no silent program** in 384 programs and 39 flags (about 18,000 renders). The output is clamped at exactly 1.0: nothing is above 0 dBFS, but 9 programs reach full scale on a four-note chord at velocity 100 and 86 on an 11-note chord at velocity 127 (B3 Shade: 9.6 % of the samples). The hardware clips peak at -2.9 to -11.6 dBFS. No firmware master limiter word is known (section 6).
6. **Already default, nothing left**: synth and piano layer level `(v/127)^2` (D87, D281), arpeggiator walk and gate (D166, D168), morph law (D159, D166), piano Touch curves (D165), synth velocity law (D142), FX parity ports and LP24 amp (D173, D325), Ladder24 law (see section 7). These are in [firmware-flag-audit](firmware-flag-audit.md) s2 and were not re-measured except as part of `--firmware-all`.

## 2. Method

- **Program set:** all 384 factory `.ns4p` (173 piano+synth, 90 synth, 77 piano, 16 organ+piano+synth, 12 organ, 10 organ+synth, 6 organ+piano). Engine family = sections enabled in either scene.
- **Render (`fw_parity_sweep`):** notes 48, 55, 64, 72 at velocity 100 held 2.08 s, 2.73 s analysed (`program_rank` convention, ASSUMED), 48 kHz, mono mean of L and R. Metrics: RMS dB, peak, spectral centroid, and the six hardware-clip bands of `tools/video_ref.py` (sub 20 to 120, low 120 to 400, mid 0.4 to 1.5 k, presence 1.5 to 3 k, brilliance 3 to 8 k, air 8 to 20 kHz) as dB shares of the total.
- **Variants (`parity_variants.rs`, 39):** the engine default plus exactly one flag, parsed by `FirmwareOptions::from_args`, so a variant means what the same `ns4 render-patch` flags mean. Flags that need the user's OS image (`--b3-bass-processor`, `--b3-processor`, `--synth-wave-bank`) are not in the table. Value flags that are research knobs (`--synth-shape`, `--synth-unison-gain`, `--synth-super-lp24`, `--synth-filter-law`) are left out.
- **Count rule:** "over" = |ΔRMS| above 3 dB or |Δcentroid| above 500 Hz against the default render of the same program. "Moved" = above 0.05 dB or 5 Hz.
- **Rates:** the default render at 44.1 and 96 kHz against 48 kHz, same seconds of audio. **Velocity:** 40 and 127 against 100.
- **Health:** the chord above, plus an 11-note chord (36 to 84) at velocity 127 for every program; NaN/Inf, samples above 1.0, samples at 1.0.
- **Hardware gap:** `tools/emu_vs_hw.py --confirmed-only` on the six clips whose slice and note events were cached locally (organ B3 A:14, Vox A:84, Pipe A:38, piano Velvet A:61, synth Smooth Lead A:87, A:25 Sidechain), default plus every flag of the clip's engine scope. Score = mean |band delta| over five bands (lower is better), RMS delta = emulator minus hardware. The other Part A segments (Farfisa, Felt, White Grand, more synth leads) could not be re-run: their hardware slices are not on this machine. Absolute scores do not match [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md) (defaults and event files changed since 2026-11-13); only the change per flag is used.

Limits: one note set per program; no wheel, aftertouch, pedal or master-clock input, so morph, sustain and PUMP-sync paths are under-exercised; the metrics are shape and level, not timing; the hardware clips are lossy room recordings at unknown velocity ([emulator-vs-hardware-audio](emulator-vs-hardware-audio.md) s1).

## 3. Ranking of the opt-in flags (programs moved, of 384)

`Ev` = status of the underlying law in the repo docs (`VERIFIED`, `EMPIRICAL`, `ASSUMED`, `MIXED`: some words verified, some roles assumed). `Clips` = change of the gap score on the clips that carry the engine (negative = closer to the hardware), and the RMS delta of the flagged render against the clip where it matters. Rows with 0 programs over are in section 3.1.

| # | Flag (`render-patch`) | Ev | Over | Moved | Median / p95 \|ΔRMS\| dB (moved) | Clips | Reading |
|---|---|---|---|---|---|---|---|
| 1 | `--piano-slew-fw` (and with `--firmware-piano-chain`: 140 / 12.2) | MIXED | 140 | 148 | 14.5 / 18.7 | Velvet score +0.07, RMS +8.5 dB default, -8.1 dB flagged | Level only (shape unchanged). The hardware sits between: the two-clip conflict of D72. BLOCKED on OQ20 |
| 2 | `--synth-filter-gain` | MIXED | 78 | 207 | 2.6 / 5.5 | Smooth Lead 0.00, A:25 +0.40 | Oracle P rows for the filter gain; no clip improves. Committed clips: fails the D22 bar (4 clips over, [synth-p-rows-clip-separation](synth-p-rows-clip-separation.md) s3) |
| 3 | `--synth-oracle` (coupled P + unison weights) | MIXED | 67 | 142 | 2.7 / 8.0 | Smooth Lead 0.00, A:25 +0.12 | Same family as 2; fails the bar on `synth_80s` (+0.49) and `synth_megaline` (+3.5 dB), `synth_80s` is a Ladder24 clip measured before D276 / D336, `synth_megaline` is LP12 SUPER (s3 of the same note) |
| 4 | `--fx-defaults-firmware` | VERIFIED | 55 | 341 | 0.8 / 5.0, centroid up to 1.46 kHz | Vox **+1.13**, others 0.0 to +0.14 | Words VERIFIED (D101), no init-patch clip (OQ34); one clip worse. The sweep loads each program first, so the flag overwrites its saved FX settings with all eight table values: the 55 programs and the Vox +1.13 measure a preset reset, not only the constructor defaults (seven of the eight are already adopted; the remaining difference is the `reverb_mix` default, not measured separately) |
| 5 | `--organ-level chain` | MIXED | 23 | 32 | 6.8 / 11.0 | B3 **-4.13** (RMS -13.4 dB), Vox +0.05 (RMS -6.0), Pipe +0.26 | The verified chain level; 23 of the 44 organ programs; see 3.2 |
| 6 | `--synth-fw-adr-law` | MIXED | 21 | 258 | 0.8 / 4.1, centroid up to 3.8 kHz | Smooth Lead +0.11, A:25 -0.07 | ARM ADR law; 258 programs move a little, 21 a lot |
| 7a | `--b3-tail off` (ablation; the default is on) | MIXED | 9 | 19 | 2.1 / 6.7 | no change on the B3 clip (its tail is already on) | Switches the B3 wheel bank to the version without tail; organ programs only |
| 7 | `--tone-source firmware` (organ banks) | MIXED | 17 | 27 | 3.4 / 18.3 | B3 -1.00, Vox -0.64 (RMS **+10.5 dB**), Pipe 0.00 | Better shape on B3 and Vox, Vox 10 dB too loud |
| 8 | `--synth-fw-fm` | ASSUMED | 16 | 23 | 5.6 / 12.4 | no FM clip | 16 of the 25 FM programs; level unvalidated (D305) |
| 9 | `--tone-source b3wheels` | MIXED | 13 | 16 | 5.5 / 20.9 | B3 0.00, Vox -0.64, Pipe **+1.28** | No B3 gain, Pipe worse |
| 10 | `--synth-unison-weights` | MIXED | 12 | 30 | 2.9 / 6.0 | 0.00 | Supersaw voicing; no clip changes |
| 11 | `--leslie firmware` | MIXED | 12 | 17 | 4.0 / 12.4 | B3 **-4.40** (RMS -11.0 dB) | Best B3 shape gain of any flag, 11 dB too quiet |
| 12 | `--synth-stage3` (raw filter type 3) | VERIFIED | 10 | 31 | 0.5 / 12.1, centroid up to 3.1 kHz | no clip | 61 filter layers use it (D177) |
| 13 | `--rotary-drive unity` / `scaled` | EMPIRICAL | 7 / 6 | 10 | 4.5 / 6.9 | B3 0.00, RMS -7.5 / -6.8 | Rotary organ programs only |
| 14 | `--synth-fw-env-law` | MIXED | 6 | 132 | 0.2 / 1.3 | Smooth Lead **+2.76** | Clip says no |
| 15 | `--measured-laws` | EMPIRICAL | 5 | 119 | 0.2 / 1.3 | Smooth Lead **+1.78** | Clip says no; stays opt-in |
| 16 | `--fx-compressor-first` | ASSUMED | 5 | 78 | 0.5 / 3.6 | A:25 -0.14 | Bisect of D214 |
| 17 | `--firmware-reverb`, `--firmware-fx-ports reverb-mix` | VERIFIED / MIXED | 4 / 2 | 348 / 345 | 0.4 / 1.1 | B3 +0.16 / +0.11, Vox +0.35 / +0.19, Pipe -0.05 / -0.10 | Reaches every program, rarely above 3 dB; consistent with the owner's by-ear verdict (opt-in) |
| 18 | `--tone-source vox` | MIXED | 2 | 3 | 3.4 / 3.8 | none | Three programs only |

### 3.1 Flags that move less than the criterion, or nothing

| Flag | Over | Moved | Note |
|---|---|---|---|
| `--firmware-piano-chain` | 0 | 152 | median 1.7 dB louder, p95 2.6; Velvet +0.02, RMS +11.0 dB |
| `--firmware-piano-bus` | 0 | 150 | median 0.6 dB (D280 moves it away from the verified path) |
| `--piano-keyup-fw` | 1 | 130 | median 0.3 dB |
| `--firmware-piano-timbre` | 1 | 78 | median 0.5 dB; no Soft/Mid/Bright clip |
| `--synth-settled-rates` | 1 | 108 | median 0.15 dB |
| `--sample-pitch fw` | 0 | 62 | median 0.09 dB, max 0.31 dB (ASSUMED root and rate) |
| `--mod-fx-laws` | 0 | 8 | median 0.15 dB |
| `--b3-percussion-gain on` | 0 | 5 | median 1.4 dB |
| `--mod1-unit-calls` | 0 | 4 | 0.18 dB |
| **Dead under the default chain** (0 moved): `--filter-engine firmware`, `--organ-level firmware`, `--synth-res-smooth`, `--farfisa-processor on`, `--fx-idle-skip`, `--pump-clock-law`, `--synth-sustain-pedal` | 0 | 0 | see section 1 item 4 for the reasons; `farfisa_processor` and `organ_level_firmware` were not traced to a cause here (`farfisa_processor` may need the OS image of `b3_bass_firmware_status`). `--b3-tail on` equals the default (constructor `b3_tail: true`), so it is not a dead flag; its ablation `--b3-tail off` is variant `b3_tail_off` |

### 3.2 Reading the two level rows

- **Piano (`--piano-slew-fw`, `--firmware-piano-chain`).** The gap score cannot see level (it is a shape score), so the 140-program movement has no clip score. On Velvet at a uniform velocity 100 the default render is +8.5 dB over the clip, the verified SMP slew path -8.1 dB, chain plus slew -5.4 dB. **Correction (D331):** that replay velocity was the tool default; at the transcribed velocities and pedal the default is -2.2 dB on Velvet and within 3.4 dB on six clips, the slew path -12.5 to -15.9 dB, so the hardware is not between the two ([piano-level-decomposition](piano-level-decomposition.md)).
- **Organ (`--organ-level chain`).** B3 default -2.8 dB against the clip, chain -13.4 dB; Vox +0.7 and -6.0 dB. [organ-level-per-engine](organ-level-per-engine.md) found no `K` word and the native default 11.7 to 14.1 dB over the LLE host for B3, Vox and Farfisa. This sweep adds the reach: **23 of the 44 organ programs and 8.8 dB median** are at stake, and nothing outside the organ programs. Farfisa programs ignore the level law altogether (`organ-level-per-engine` finding 3).

## 4. Hardware-clip gap, default render (this run)

| Clip | Default score | RMS emu - hw (dB) | Flags that improve the score by more than 0.3 | Flags that worsen it by more than 0.3 |
|---|---|---|---|---|
| organ B3 (A:14) | 7.40 | -2.8 | `leslie_firmware` -4.40, `organ_level_chain` -4.13, `firmware_all` -1.02, `tone_firmware` -1.00 | none |
| organ Vox (A:84) | 2.89 | +0.7 | `tone_firmware`, `tone_b3wheels` -0.64, `firmware_all` -0.35 | `fx_defaults` +1.13, `fx_reverb` +0.35 |
| organ Pipe (A:38) | 2.19 | +1.4 | none | `tone_b3wheels` +1.28 |
| piano Velvet (A:61) | 2.02 | +8.5 (uniform velocity 100; **-2.2 at the played velocities**, [piano-level-decomposition](piano-level-decomposition.md), D331) | none | none |
| synth Smooth Lead (A:87) | 0.64 | -3.8 | none | `synth_fw_env_law` +2.76, `measured_laws` +1.78 |
| synth A:25 Sidechain | 4.92 | +0.7 | `fx_compressor_first` -0.14 | `synth_filter_gain` +0.40 |

Two readings. (1) The B3 clip is the only one where a firmware flag buys a large shape gain (`--leslie firmware`, `--organ-level chain`), and both lower the level by 8 to 11 dB, so shape and level pull in opposite directions there: the firmware Leslie lane is close to the hardware spectrum and far from its loudness. (2) For synths no flag in the table moves a clip by more than +0.4 in the good direction, so the 78 and 67 programs of rows 2 and 3 cannot be justified by the clips available; the EMPIRICAL env-law and measured-laws flags are clearly worse on Smooth Lead.

## 5. Host sample rate (default path, not a flag)

| Host rate | Programs flagged (>1 dB or >250 Hz) | Over (>3 dB or >500 Hz) | Median \|ΔRMS\| dB | Median \|Δcentroid\| Hz |
|---|---|---|---|---|
| 44.1 kHz | 10 of 384 | 1 (Danceflr Peak MW) | 0.17 | 8 |
| 96 kHz | 145 of 384 | 24 | 0.58 | 22 |

By family at 44.1 kHz (flagged): synth 3, piano+synth 5, piano 2. By family at 96 kHz (flagged): synth 38 of 90, piano+synth 64 of 173, piano 29 of 77, organ+piano+synth 8 of 16, organ 5 of 12, organ+synth 1 of 10, organ+piano 0 of 6. The air band is excluded from no number here: the median band change is 0.2 to 1.6 dB per band at 96 kHz and 0.1 to 0.5 dB at 44.1 kHz, so part of it is the band edges and the 20 kHz analysis limit (resampling, expected); the 24 programs below are not.

**Attribution of the 24 programs over the criterion at 96 kHz** (the same renders with the base changed, `fw_parity_sweep --base-flags`, rate renders only):

| Base | Programs still over |
|---|---|
| engine default | 24 |
| `--legacy-fx-rate` | 22 |
| `--legacy-fx-ports --legacy-fx-rate` (the pre-D173 FX set: amp, PUMP, Mod 2 only) | 11 |
| `--legacy-all` | 6 |

Reading the table by program: the D173 firmware FX ports (delay laws and time, compressor, Mod 1, EQ) carry the rate dependence of 13 programs (Bubbles Mk I, Classic Wah Clav, Stereo Wah Clav, Jazz Guitar II, Arctic Choir Whl, PWM and Noise, Big White Scape, PineScape Synth, Time Warp Saw, Modern Descender, and Cool Vibe, Crackle n Pd Whl, EP Steps, which show another rate dependence under `--legacy-all`). Other defaults (arpeggiator, morph, routing, velocity laws, strip chain) carry 8 more (Mega Line Whl, FM Cloud Whl, Danceflr Peak MW, Dramatic Opening, Statement Syn Bs, Fresh Air Keys, Long EP Ondre J, ZigZag Arp J3; all clear under `--legacy-all`). Three programs stay over under every base (J3 Soul Lead, Silent Upright, Vintage Strings). `fx/firmware_fx.rs` documents that the firmware EQ recurrence runs at the engine rate (the firmware's is 43,402 Hz), so tone-stack frequencies scale with the host rate, and that the Mod 1 LFO runs at the firmware frame rate. Which stage does what per program is not resolved here (follow-up 1, OQ61).

A first run of this audit reported 26 flagged and 5 over programs at 44.1 kHz; that was a measurement defect (the periodogram cut the 44.1 kHz window to 65,536 frames, 1.49 s, dropping the release), fixed by zero padding the full window (`power_spectrum_padded`) and re-measured. 48 and 96 kHz were unaffected (their windows are exact powers of two).

**Update 2026-12-18 (D329, PR 953):** resolved by running the FX chain at a canonical 48 kHz behind a converter; the stages are not the answer per flag, the whole chain follows the rate. Census before and after, attribution and the remaining programs: [host-rate-census](host-rate-census.md).

## 6. Output health

| Test | Programs | NaN / Inf | Panics | Silent | Samples above 1.0 | Programs with samples at 1.0 |
|---|---|---|---|---|---|---|
| 4-note chord, v100 (every program) | 384 | 0 | 0 | 0 | 0 | 9 (at most 30 samples) |
| 11-note chord 36 to 84, v127 (every program) | 384 | 0 | 0 | 0 | 0 | 86 (organ 2, organ+piano 1, organ+piano+synth 5, organ+synth 2, piano 31, piano+synth 34, synth 11) |

Worst under the stress chord: B3 Shade 25,134 of 262,144 samples at full scale (RMS -6.2 dB), Synth Clarinet 4,322, Digi Heaven 1,502, Wooden Queen 1,282. The engine clamps at 1.0, so "above 0 dBFS" can never be counted after the master; the real signal is the hard clip. Hardware peaks of the six clips are -2.9 to -11.6 dBFS ([emulator-vs-hardware-audio](emulator-vs-hardware-audio.md)). The firmware has no known master limiter word ([firmware-flag-audit](firmware-flag-audit.md) s5, follow-up 7), so this is either a missing stage or level staging that is too hot (section 3.2, organ `K`).

## 7. Velocity, and the items other sessions are fixing

**Velocity (default render, change against velocity 100, median over the family):**

| Family | v40 | v127 |
|---|---|---|
| organ | 0.0 dB | 0.0 dB |
| organ+piano | 0.0 | 0.0 |
| organ+synth | -0.3 | +0.2 |
| organ+piano+synth | -2.0 | +0.6 |
| piano | -10.9 | +1.8 |
| piano+synth | -6.2 | +1.8 |
| synth | -4.1 | +1.7 |

The organ is velocity-insensitive (right for tonewheels and pipes). The piano range v40 to v127 is 12.7 dB median. There is no hardware reference for the velocity curves except the Touch curves (D165); the System-menu MIDI velocity curves and the mouse velocity are still ASSUMED ([assumed-constants-audit](assumed-constants-audit.md) s5). Not ranked.

**In progress in other sessions, not redone here:** cutoff LFO depth law default (PR #946, D326, A:17 Dual Gates dark), Ladder24 host-rate defect (PR #944, D327; it is the same class as section 5, so the rate census above should be re-run after it merges), plugin level re-arm (PR #947, D328, OQ57). PR #945 (A:11 organ balance) and #943 (second reference video) are research notes.

**Arpeggiator gate and pattern timing:** both firmware paths are default (D166, D168, ARM-verified on 30 replays, no hardware clip, OQ32); not measured again.

## 8. Provenance census

`git grep` of `crates/nord-core/src` finds `VERIFIED` on 846 lines, `EMPIRICAL` on 173 and `ASSUMED` on 382 ([by file](data/firmware-parity-audit-provenance-by-file.csv)). In the audio-path directories (`engine`, `fx`, `organ`, `piano`, `synth`, `sinc`, `dsp`, `midi` and files named after them): 785 VERIFIED, 165 EMPIRICAL, 352 ASSUMED lines over 326 files. The files with the most `ASSUMED` lines on the audio path: `synth/mod.rs` (9), `piano.rs` (8), `synth/p_table.rs` (8, plus 11 EMPIRICAL), `synth/render.rs` (7), `synth/fw_filter.rs` (7), `piano/downstream.rs` (7), `fx/mod1_dynamic.rs` (7), `organ/vibrato_bank.rs` (6), `fx/tables.rs` (6). A tag is a statement in a comment, not a call-graph proof; a path-level census of which `ASSUMED` constants the default render actually reaches is the follow-up that would replace this count (follow-up 6). The ASSUMED items with the largest audible reach found in this audit are the receiver scale behind rows 1 and 5 (OQ20, OQ24), the synth P table (EMPIRICAL, rows 2 and 3), the FM operator placeholder (row 8), the engine reverb network and delay mix (rows 17), and the absent master stage (section 6).

## Implications

- The ranking by programs moved is dominated by two level questions (piano slew, organ `K`) that the available evidence cannot settle: each firmware-faithful path and the default sit on opposite sides of the hardware clip, so the missing term is a receiver or master stage, not the law the flag carries. Flipping either on the flag's evidence would trade a +8 dB error for a -8 dB one.
- The cleanest fix targets need no hardware clip: the host-rate dependence (section 5) and the dead or mislabelled flags (section 1 item 4). Both are decidable from the code and the LLE.
- Rows 2 to 3 and 14 to 15 show the opposite problem: flags that move many programs while no clip improves. They should stay opt-in until a clip says otherwise (D22).
- `--leslie firmware` and `--tone-source firmware` are the only flags with a large shape gain on a hardware clip (B3 -4.40 and -1.00); both cost level (-11.0 dB, and +10.5 dB on Vox). A level calibration of the organ bus (OQ24) is the precondition for a flip.
- There is no output health defect (no NaN, Inf or panic over about 18,000 renders), but the hard clamp is reached by 86 programs under a dense chord while the hardware clips peak 3 to 12 dB below full scale.

## Follow-ups

1. **Host-rate dependence (bean ns4-7l7r):** bisect the 24 programs at 96 kHz per default flag and per FX port, fix the stages whose recurrence follows the host rate, re-run `fw_parity_sweep --rates` as a regression check (target: no program over 3 dB or 500 Hz at 44.1, 48, 96 kHz). Re-run after PR #944 merges.
2. **Piano level truth (bean ns4-gf6r, answered in part, D331):** the +8.5 dB was the uniform velocity 100 replay; the default is within 3.4 dB of six clips at the played velocities and the SMP path is 10 to 16 dB under all of them, so the hardware is not between the two. Open: the missing 13 dB stage between the SMP gain words and the DAC (OQ20).
3. **Organ level (bean ns4-b1e0):** trace the term between the PNO lane and the clips (FX core 2 input, OQ24); Farfisa ignores the level law.
4. **Synth P rows and filter gain (bean ns4-85lr):** find or record one hardware clip that separates `--synth-filter-gain` and `--synth-oracle` from the default (rows 2 and 3), or retire them as research aids. Status 2026-12-19: no code defect; the committed 16 clips fail the D22 bar for both; the three local runs that decide are in [synth-p-rows-clip-separation](synth-p-rows-clip-separation.md) s4.
5. **FX defaults (bean ns4-3o4j), answered in part (D347):** the 55 programs and Vox +1.13 were a preset reset (the flag ran after the load); the flag now skips loaded programs, [fx-defaults-reset-split](fx-defaults-reset-split.md). Open: init-patch clip (OQ34).
6. **Dead flags and labels (bean ns4-juei), done (D347):** causes recorded (`--filter-engine firmware` redundant under the strip chain, `--organ-level firmware` is the model default for Pipe, Vox, B3, `--synth-res-smooth` default on since D327, `--farfisa-processor` needs the OS update file); GUI texts say so.
7. **Master stage (bean ns4-f9dk), answered for the FX output ([master-stage-clamp](master-stage-clamp.md), D338): hard clips on all four pairs, no limiter (s6 checked on v1.68); lane code not decoded.** Original text: search the ARM and FX images for a master limiter or soft clip word; if none, decide whether the engine's hard clamp should be a model of the hardware output stage.
8. Re-run the clip comparison on the six Part A clips whose slices are not local (Farfisa, Felt, White Grand, Pearl, four more synth leads) when the video is available, to add clip evidence for rows 5 to 8.
9. Extend the sweep with a wheel, aftertouch, sustain pedal and Master Clock input, so the morph, sustain and PUMP paths move (the dead rows of 3.1 are partly a limit of the input).

## Reproduce

Run this in PowerShell 7 (`pwsh`). The audit tool reads UTF-8; `>` and `Set-Content` write UTF-8 without a BOM there, but Windows PowerShell 5.1 writes UTF-16LE (`>`) or the system code page (`Set-Content`) and the tool then fails to parse the shards.

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-fwaudit'
cargo +1.100.0 build --release -p nord-tools --bin fw_parity_sweep
cargo +1.100.0 build --release -p nord-core --bin ns4
$t = "$env:CARGO_TARGET_DIR\release"
$bk = '.reference\Nord Stage 4 Factory Restore RevK v1.66.ns4b'
foreach ($k in 0,1,2) { & "$t\fw_parity_sweep.exe" $bk --jobs 24 --every 3 --skip $k --rates 44100,96000 --velocities 40,127 > "s$k.jsonl" }
Get-Content s0.jsonl, s1.jsonl, s2.jsonl | Set-Content all.jsonl
& "$t\fw_parity_sweep.exe" $bk --variants none > chord.jsonl
& "$t\fw_parity_sweep.exe" $bk --variants none --notes 36,43,48,52,55,60,64,67,72,76,84 --velocity 127 > stress.jsonl
& "$t\fw_parity_sweep.exe" --list-variants > variants.json
uv run python tools/fw_parity_audit.py hw-spec --variants variants.json --ids organ_b3 organ_vox organ_pipe piano_dry synth_lead super_lp24_sidechain --out spec.json
uv run python tools/emu_vs_hw.py --video <Part A .webm> --backup $bk --ns4 "$t\ns4.exe" --spec spec.json --workdir <dir with <clip>/hw.wav and events.json> --confirmed-only --out hw-results.json
uv run python tools/fw_parity_audit.py table all.jsonl --variants variants.json --hw hw-results.json --chord chord.jsonl --stress stress.jsonl --out table.json --csv programs.csv
uv run python tools/fw_parity_audit.py provenance --out provenance.csv
```

`emu_vs_hw.py` needs `--video` and `--backup` to exist even when the hardware slices and note events are cached in the work dir.
