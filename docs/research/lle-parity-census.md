# LLE parity census: which firmware lanes the native core matches, which it does not, and what is left to bring over

- **Checked:** 2026-12-20 (`main` @ `03826a60f`, OS v1.66, release build `cargo +1.100.0`)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (12 factory programs), v1.66 images in a golden directory (`C:/tmp/lledir6`: ARM `bank0_CODE.bin` / `bank0_SRAM.bin`, FX, ORG, PNO, SMP, SY, `boot_log.jsonl`, `sample.nsmp4`, `piano.npno`), `lle_golden` (`crates/nord-lle/src/golden/`), `ns4 render-patch`, `fx_parity_null`, `tools/lle_parity_census.py` (new, `tools/tests/test_lle_parity_census.py`), `tools/compare_core_lle.py`, `tools/make_program_eeprom.py`. Read: [golden-audio](golden-audio.md), [core-vs-lle-audio](core-vs-lle-audio.md), [lle-sy-layers-measured](lle-sy-layers-measured.md), [firmware-parity-audit](firmware-parity-audit.md), [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md), [organ-level-per-engine](organ-level-per-engine.md), [chain-tap-census](chain-tap-census.md), [lle-fx-stage-install](lle-fx-stage-install.md), [lle-program-reverb](lle-program-reverb.md), [b3-leslie-native-vs-lle](b3-leslie-native-vs-lle.md), [arm-dsp-live-link-synth](arm-dsp-live-link-synth.md), [lle-engine spec](../specs/lle-engine.md). Data: [lle-parity-census.json](data/lle-parity-census.json) (numbers only, D20, D128). No firmware bytes, programs, samples or WAVs are committed.
- **Question:** engine lane by engine lane and FX slot by FX slot, does the LLE (the firmware's own ARM and SHARC images, `crates/nord-lle`) produce audio for a held key today, is it compared with the native core (`crates/nord-core`), by how many dB and in which bands do they differ, what is the first missing step where it is silent, and which firmware-verified laws is the native default still not using?

Tags follow `.agents/rules/provenance-in-code.md`: **VERIFIED** (reproduced by a command below), **EMPIRICAL** (one run of this harness), **ASSUMED**. No default is changed (D22).

## 1. Short answer

1. **Of 11 lanes run, 6 sound at the LLE host and 5 do not.** Sounding: organ B3, Farfisa, Pipe, sample layer A, piano (only with the SMP bus tap stand-in, ASSUMED), and organ Vox (only with the opt-in FX stand-ins; with the golden defaults its lane sounds and the host is digital silence). Silent: three synth programs (Smooth Lead, Dance Lead, Boxxx) and two SAMPLE programs whose sample sits on layer B or C (Glass Pad, Hangar Choir). FX Core 2 is silent in every run. EMPIRICAL (section 3).
2. **Only the organ lanes are compared with the native core with a usable level meaning.** Lane (before FX) native minus LLE, held RMS: Vox +0.7 dB, Pipe +0.7, Farfisa +5.2, B3 +6.8 (+2.6 with the stand-ins). The host gap is much larger (+17 to +24 dB with the golden defaults, +10 to +16 with the stand-ins) because the LLE host is the lane times a flat 0.151 and carries none of the program's FX. So the large organ level gap of the audit (+12 to +14 dB) is in the missing LLE stages, not in the native organ lane, which agrees with [organ-level-per-engine](organ-level-per-engine.md) (no `K` word in the firmware path).
3. **Spectrum is the real organ gap, not level.** LLE lane minus native, high band 2 to 8 kHz (default render): B3 -40.5 dB, Farfisa -27.2, Vox -11.2, Pipe -4.4; mean absolute shape error 14.1 (B3), 8.6 (Vox), 8.5 (Farfisa), 5.9 (Pipe) dB. For B3 and Farfisa the LLE lane has almost nothing above 2 kHz: percussion partials, key click and vibrato sidebands exist only in the native core ([core-vs-lle-audio](core-vs-lle-audio.md) s9: the lane adds no percussion partial).
4. **FX slots are validated against the firmware model, not through the LLE.** Default chain (`FirmwareFx::PARITY`) against the single-port firmware model nulls at -314 dB or better for Mod 1 (36 cases), Mod 2 (36), EQ (6) and delay (3); the **compressor is only -47.7 to -48.8 dB at amounts 64 and 127 (it was -85.6 to -89.7 dB on 2026-11-18)**, reverb is not ported by default (null -20.8 to +17.0 dB). The LLE host carries none of these stages (the ARM writes no stage record on its own). Section 4.
5. **Piano is audible in the LLE only with two stand-ins** (SMP bus tap and the D283 pace); the native render is 7.4 dB louder at the SMP lane and 10.8 dB at the host on Astoria Grand.
6. **New finding:** the compressor null regression (item 4), and the native-versus-LLE comparison for synth does not exist yet (section 5, the LLE synth lane is another session's task).

## 2. Method

| Item | Value |
|---|---|
| Programs (one per lane) | B3 Old Forest, Vintage Vox J3, Farfisa II, Cathedral Pipes (organ B3, Vox, Farfisa, Pipe), Astoria Grand (piano), Smooth Lead, Dance Lead, Boxxx (synth), Acoustic Guitar (sample A), Glass Pad (sample B), Hangar Choir (sample B and C) |
| LLE | `lle_golden --scenario pno-key` (organ, synth, 12,000 ticks), `smp-key` (piano, 6,000 ticks, `PianoBindAtArm`, SMP bus tap), `sy-key` (sample, 12,000 ticks, `BindAtArm` with the Accordion stand-in sample for every layer, PCM feed). The program is stored in the three scenario EEPROM files by `tools/make_program_eeprom.py`; note 60 velocity 100, on at 1/8 and off at 5/8 of the run (golden script), volume 127 (ASSUMED panel setting) |
| Config `plain` | golden defaults (the pin configuration) |
| Config `route` | opt-in stand-ins of the organ notes: `NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 NS4_LLE_FX_INSTALL=1000,25` ([lle-amp-stage](lle-amp-stage.md), [organ-level-per-engine](organ-level-per-engine.md)) |
| Native | `ns4 render-patch ENTRY --backup BK --note 60 --velocity 100 --frames 24000 --hold H`, H = the LLE note length (`native_hold_frames`: 12,000 frames for the 12,000-tick lanes, 6,000 for the 6,000-tick piano run, so the native note ends when the LLE note ends), as `def` (product defaults) and `all` (`--firmware-all --firmware-routing`) |
| Metrics | `compare_core_lle.compare`: held window 0.0875 s after the first sound for up to 0.25 s, mono, 5 bands, 19 third-octave shape bands after gain removal, onset by the 2 ms frame within 30 dB of the peak. "Native minus LLE" is the native render minus the LLE capture; a positive number means the native core is louder |
| Audible | the chip stream or host buffer peak is above 0 for a held key (`silent` / `driven` label of `lle_golden`) |

Limits: one note, one velocity, one program per lane, one run each (deterministic); the LLE sample lanes use one stand-in sample (Carina Accordion) for every layer so the SAMPLE level rows are not a parity claim; the piano row needs the bus tap; the 12,000-tick window is 0.5 s.

## 3. Lane census (measured)

Columns: stages that sound (peak above 0 at that chip), then the held-window RMS difference native minus LLE at the lane tap (pno1, smp or sy, before FX1) and at the host, for the default render and for `--firmware-all`. Full numbers: [lle-parity-census.json](data/lle-parity-census.json).

| Lane (program) | Config | Stages that sound | Lane, def / all (dB) | Host, def / all (dB) | Shape err (lane, dB) | LLE minus native high band 2 to 8 kHz (lane, dB) |
|---|---|---|---|---|---|---|
| organ B3 (Old Forest) | plain | pno1, fx1, host (host -36.4 dBFS) | +6.8 / +7.9 | +23.3 / +24.3 | 14.1 | -40.5 |
| organ B3 | route | same (host -23.8 dBFS) | +2.6 / +3.7 | +12.0 / +13.1 | 11.4 | -29.8 |
| organ Vox (Vintage Vox J3) | plain | **pno1 only; fx1 and host exact 0** | +0.7 / +12.9 | silent | 8.6 | -11.2 |
| organ Vox | route | pno1, fx1, host (host -33.0) | +1.5 / +13.6 | +16.1 / +28.2 | 4.6 | -3.4 |
| organ Farfisa (Farfisa II) | plain | pno1, fx1, host (-34.2) | +5.2 / +5.7 | +24.3 / +24.8 | 8.5 | -27.2 |
| organ Farfisa | route | same (-23.9) | +4.6 / +5.1 | +15.3 / +15.8 | 6.5 | -15.5 |
| organ Pipe (Cathedral Pipes) | plain | pno1, fx1, host (-34.1) | +0.7 / -1.6 | +17.1 / +14.8 | 5.9 | -4.4 |
| organ Pipe | route | same (-27.2) | +0.8 / -1.5 | +10.3 / +8.0 | 5.9 | -4.5 |
| piano (Astoria Grand) | plain, SMP bus tap | smp, fx1, host (-15.6) | +7.4 / +7.5 | +10.8 / +10.9 | 5.8 | -6.7 |
| synth (Smooth Lead) | plain | **none** (pno2 gets 19,423 posts incl. the key words) | not comparable (native peak -19.0 dBFS) | silent | | |
| synth (Dance Lead) | plain | none | native peak -21.4 dBFS | silent | | |
| synth (Boxxx) | plain | none | native peak -15.2 dBFS | silent | | |
| sample A (Acoustic Guitar) | plain | sy, fx1, host (-23.5) | -10.0 / -9.7 | +9.4 / +9.6 | 12.4 | +16.2 |
| sample B (Glass Pad) | plain | **none** (sy 337 posts) | native peak -27.1 dBFS | silent | | |
| sample B and C (Hangar Choir) | plain | none | native peak -30.9 dBFS | silent | | |

EMPIRICAL (one run each, deterministic). Readings:

- **Level at the lane is within 7 dB for every organ engine** (Vox and Pipe within 1 dB with the default render; `--firmware-all` is 13 dB louder on Vox and 2 dB quieter on Pipe, not explained here). The B3 default is already the D225 `B3Wheels` path with the firmware level law, and the route stand-ins move the LLE lane itself by 4.2 dB (+6.8 to +2.6) because the FIR accelerator restores the Leslie tail ([b3-leslie-fir-accel](b3-leslie-fir-accel.md)).
- **The host gap is the FX chain and the master**: host minus lane is +16.5 dB (B3), +19.1 (Farfisa), +16.4 (Pipe) and +3.4 (piano) with the defaults; it falls to +9.4 (B3), +10.7 (Farfisa) and +9.5 (Pipe) dB with the stand-ins, and is not a model comparison until the program's FX run in the LLE (item 2 of section 6).
- **Vox is the one organ lane whose host is silent under the golden defaults** while pno1 peaks at -24.2 dBFS: with the golden defaults the FX stage chain is not installed (item 2 of section 6), and the other organ lanes only reach the host through the flat master path; with the route stand-ins the Vox host sounds (-33.0 dBFS).
- **Sample A**: the LLE sample is a stand-in accordion for a guitar program, so the -10.0 dB lane / +9.4 dB host rows and the 16 dB high-band excess show a different sample, not a native error. Sample level parity needs the program's own sample (item 3).
- **Hangar Choir and Glass Pad** start the SY voice (337 messages) and stay silent, as [lle-sy-layers-measured](lle-sy-layers-measured.md) found: the SY writes frame words 2 to 5 and the golden bus never reads `NS4_LLE_SY_LAYERS`. With the flag in `lle_engine_run --sample` the host peaks stay near 0.003 to 0.005 (full scale 1.0) with one stand-in sample, far below the native peaks; that run was not repeated for this census.

## 4. FX slots, master and Leslie

LLE through the engine means the stage runs inside the booted firmware. "Native vs firmware model" is `fx_parity_null` on 65,536 frames of noise: the default chain (`FirmwareFx::DEFAULT` = `PARITY`, every port on except reverb) against the single-port model that is checked word for word against the SHARC oracle, null depth in dB (more negative is better; -300 is bit-exact). Run 2026-12-20, [lle-parity-census.json](data/lle-parity-census.json) `fx_null`.

| Slot | LLE through the engine | Default chain vs firmware model | Where the firmware parity was shown | Tag |
|---|---|---|---|---|
| Amp (type 1 to 11, drive 0 to 127) | **Yes, installed by the pump** (`0x124AF2` x3 and `0x124CD0` x2); transparent (median -0.2 dB, [lle-amp-stage](lle-amp-stage.md) 6) | 27 cases: -336 to -323 dB for drive 0 and 5; drive 10 reads 0.0 (the port is silent there, D158, OQ38) | oracle D158 | EMPIRICAL (run), the drive 10 rows are the known port gap |
| Mod 1 (A-PAN, TREM, RM, A-WAH, WAH, PUMP) | No (no stage record) | 36 cases -325.5 to -316.3 dB | laws exact at 44 values ([fx-mod1-validation](fx-mod1-validation.md)); oracle null -72 dB or better | VERIFIED |
| Mod 2 (PHAS, FLANG, CHOR, VIBE, ENS, SPIN) | No | 36 cases -327.5 to -320.2 dB | oracle null -72 dB or better; ENS and SPIN against the FX chip -77.7 / -95.0 dB ([fx-mod2-validation](fx-mod2-validation.md)) | VERIFIED |
| Delay (laws, time, tempo) | No | 3 cases -326.9 to -324.4 dB | time law and tempo sync VERIFIED (D64, [fx-delay-tempo](fx-delay-tempo.md)) | VERIFIED |
| Compressor | No | 4 cases: -326.0 (amount 32) but **-48.8, -47.7 and -48.8 dB** (amounts 64, 127, 64 fast); `program-ranking-fx` s3.3 had -89.7 to -85.6 dB on 2026-11-18 | image row against the oracle chain -102 to -108 dB ([fx-compressor-row](fx-compressor-row.md)) | EMPIRICAL (regression since the note, cause unknown, bean ns4-aj6l) |
| Tone stack / EQ | No | 6 cases -334.2 to -314.5 dB | `fw_tone_stack` oracle golden ([fx-eq-words](fx-eq-words.md)) | VERIFIED |
| Reverb (12 types) | Routines are installed with the unit edit, **tail silent** (record line lengths `+0x34`, `+0x38` never written, D323, [lle-program-reverb](lle-program-reverb.md)) | **Not ported by default**: 24 cases, null -20.8 dB at amount 32 and +4.9 to +17.0 dB at 127 | firmware-reverb opt-in (VERIFIED words, MIXED) | EMPIRICAL |
| Leslie (B3 rotary) | Yes with the pump and FIR accelerator ([b3-leslie-fir-accel](b3-leslie-fir-accel.md)) | the default engine rotary is dark against the LLE chain (presence share -45.3 against -2.8 dB, brilliance -75.4 against -20.1); `--leslie firmware --leslie-ring firmware` matches it (-2.4 / -17.2 dB) | the hardware clip prefers `advance` (score 5.6 against 8.91 for ring `firmware`), OQ42 | VERIFIED (run), hardware gap open |
| Master / DAC | **Yes**: FX1 master 0.1866 times the mixer, DAC word `fix(clip(2 x))`; host = lane x 0.151 when no stage acts | none: the native core has no master stage and clamps at 1.0 (86 programs reach full scale on an 11-note chord) | [lle-amp-stage](lle-amp-stage.md) addenda 6 to 12; ns4-f9dk | VERIFIED (words), the native gap is a missing stage |
| FX Core 2 | **No**: silent in every run, gets no program data from the ARM | n/a | PR 894, [lle-fx-stage-install](lle-fx-stage-install.md) | EMPIRICAL |

## 5. First missing step per silent or uncompared lane

| Lane | First missing step (existing probe tools) | Owner / status |
|---|---|---|
| **Synth** (3 of 3 silent) | The key words reach PNO core 2 (`DM 0xC1DCC/0xC1DCD`: 0x0B00E221/0x0B00E280 at pass 1,357, 0x0800E2xx at the release, pass 6,782 in `wav_plain/pno-key_12000_pno2_posts.txt`), and pno2 gets 19,423 posts; its stream and the host stay exactly 0. The standalone live link of the same program reaches a voice window peak of 0.45 on PNO core 2 ([arm-dsp-live-link-synth](arm-dsp-live-link-synth.md)), and "the synth voice ends in the channel record, not in a lane": the engine taps `Lane{set 2, pair 0}` of the tone chips ([lle-engine-run](lle-engine-run.md) finding 2). The step between the voice's channel record (`0xC1F89`) and the lane the tap reads is not in the engine. A `lle_engine_run` run with the key held (2,500 ticks) shows pno2 in/out 0.0 and no non-finite words | the session on the LLE synth lane (id local_a6d36df4); not touched here. Bean ns4-y6wg re-runs this census when it lands |
| **Sample layers B and C** | Golden bus never routes SY words 2 to 5 to FX1 (`enable_sy_layer_routes` is called only by `LleEngine::new` and `lle_sharc_bus`); the ARM voice start itself works (337 SY messages) | bean ns4-jejc (a small opt-in in `golden/fw.rs`, with a test that fails first) |
| **Sample own samples** | The ARM has no storage model: `sample_bind.rs` hooks the loader and writes the library directory by hand; one stand-in file serves every layer; the SY unpacker consumes the chain stream correctly once aligned ([golden-audio](golden-audio.md) s20) | the FFS mount path of s21 to s23, bean ns4-jejc |
| **Vox host silent (plain)** | The FX stage chain stays on the null stubs because the ARM never installs the 35 stages (`0xC021EEA0` pump never entered, writers `0xC021D928` / `0xC021DA80` / `0xC021DC14` never run) | bean ns4-xic0 |
| **Piano** | The ARM's post-recall settle job writes 0.0 to the four SMP gate words `0x9403E`, `0x94042`, `0x94046`, `0x9404A` at ticks 419 to 443; what re-opens them is unknown (the type 12 event of `0xC00A5270` is never delivered, the select `0xC00AAA58` is only called by the harness bind) | bean ns4-d83b, OQ49 |
| **FX slots (Mod 1, Mod 2, delay, compressor, EQ)** | Not installed through the engine; native parity is shown against the firmware model and the oracle only | bean ns4-xic0 |
| **Reverb** | Record fields `+0x34`, `+0x38` (line lengths) are never written, so the type block saturates (`0x80000000` / `0x7FFFFFFE`) and the tail is silent | bean ns4-vb5h, D323 |
| **Arpeggiator, morph, velocity laws** | ARM-side, outside the audio chain: verified by ARM replays (D159, D166, D168), not part of an LLE audio comparison | no gap |

## 6. Ranked plan (by audible impact)

Impact = programs reached times the dB or spectral gap, using the 384-program sweep of [firmware-parity-audit](firmware-parity-audit.md) and the six hardware clips of [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md) (default scores: B3 7.40, Vox 2.89, Pipe 2.19, Velvet piano 2.02, Smooth Lead 0.64, A:25 4.92; no firmware flag moves a synth clip by more than +0.4 in the good direction). Epic [ns4-tg1t](../../.beans/ns4-tg1t--lle-parity-census-bring-the-firmware-lanes-into-th.md). The parity audit items it already carries (host rate ns4-7l7r, organ level ns4-b1e0, piano level ns4-gf6r, synth P rows ns4-85lr, FX defaults ns4-3o4j, dead flags ns4-juei, master stage ns4-f9dk, taps ns4-7d2q) are not repeated.

| # | Item | Reach | Gap (this census) | Bean |
|---|---|---|---|---|
| 1 | Synth lane end to end: native versus LLE once the LLE synth lane sounds | 263 of 384 programs have a synth layer | no comparison today; native synth flags (filter gain 78, oracle P 67, ADR 21, FM 16, stage3 10 programs) validated in isolation only | ns4-y6wg (blocked on the LLE synth session) |
| 2 | LLE FX stage install: the ARM event that starts the pump | every program; the host of every lane | host gap +10 to +24 dB for organs, Vox host silent, FX slots not testable | ns4-xic0 |
| 3 | Sample layers B and C and the program's own sample | 113 SAMPLE programs, 59 with a B or C sample | 2 of 3 sample lanes silent; the A row is a stand-in | ns4-jejc |
| 4 | Organ lanes: percussion step, B3 high band, Farfisa level law | 44 organ programs | B3 high band -40.5 dB, percussion +12 dB native only, Farfisa +5.2 dB at the lane | ns4-7hud |
| 5 | Piano lane without the SMP bus tap | 155 piano programs | lane +7.4 dB, host +10.8 dB, 6.7 dB high band | ns4-d83b |
| 6 | Reverb line lengths and the native reverb against the firmware reverb | 348 programs (flag reach), 12 types | null +17 dB at amount 127, tail silent in the LLE | ns4-vb5h |
| 7 | Compressor default null regression | programs with the compressor on | -88 dB to -48 dB depth | ns4-aj6l |

Existing beans that the census confirms and re-ranks, no new bean: **ns4-b1e0** (organ level: the LLE says no `K`, the lane is within 7 dB, the term sits between the lane and the clip, FX Core 2 first), **ns4-f9dk** (master stage: the LLE has the DAC word and 0.1866, the native core has nothing), **ns4-7l7r** (host rate: PR 953 landed, re-run the rate sweep).

### 6.1 Firmware-verified laws that are still opt-in or unused by the native default

From the parity audit table plus this census. "Verified" means the law matches the firmware or the LLE; none is a default because D22 asks for a hardware clip that does not get worse (D136).

| Law | Flag | Programs moved | Verified against | Why it is still opt-in |
|---|---|---|---|---|
| Piano SMP slew and chain level path | `--piano-slew-fw`, `--firmware-piano-chain` | 140 / 152 | SMP words, LLE chain | 8 to 16 dB under the clips (D331, OQ20) |
| Organ chain level (no `K`) | `--organ-level chain` | 23 organ programs | LLE lane: Vox +0.6 dB, B3 -3.5 dB | B3 clip -13.4 dB (OQ24); the term between lane and clip is unknown |
| Firmware Leslie | `--leslie firmware` (ring `firmware`) | 12 | LLE chain, presence within 0.4 dB | the clip prefers ring `advance`; OQ42 |
| Firmware reverb | `--firmware-reverb`, `--firmware-fx-ports reverb-mix` | 348 / 345 | words VERIFIED | LLE tail silent (item 6); owner's ear verdict |
| FX defaults table | `--fx-defaults-firmware` | 55 | ARM table (D101) | Vox clip +1.13 worse, OQ34 |
| Synth filter type 3 | `--synth-stage3` | 10 | SHARC (D177) | no clip |
| B3 percussion gain step | `--b3-percussion-gain on` | 5 | LLE shared word, -2.0 dB | native percussion level ASSUMED (item 4) |
| ADR law | `--synth-fw-adr-law` | 21 (258 move) | ARM | no clip separates it |
| Sample pitch | `--sample-pitch fw` | 62 (median 0.09 dB) | ARM zone words | root and rate ASSUMED |
| Piano key-up, timbre, bus | `--piano-keyup-fw`, `--firmware-piano-timbre`, `--firmware-piano-bus` | 130 / 78 / 150 | partial | below the 3 dB criterion |

Default already at firmware parity (nothing left): FX ports for Mod 1, Mod 2, EQ, delay and amp, compressor ordering (D214, see item 7), synth and piano layer level `(v/127)^2`, arpeggiator, morph, velocity laws.

## Implications

- The native organ **lanes** already sit within 7 dB of the firmware lane; the audit's +12 to +14 dB organ level gap is the part of the signal path that the LLE does not run (FX stages, master) plus the missing clip term, not a native lane error. Do not touch the organ level default on this evidence (D22).
- The largest unmeasured native surface is **synth** (263 programs): the LLE cannot say anything about it yet, so every synth flag of the audit is validated against 16 clips and ORG rows only.
- The cheapest wins for the census itself are in the harness: sample layers B and C in the golden bus (ns4-jejc) and the FX install event (ns4-xic0), both of which turn rows from "silent" to "compared".
- The FX slots are in good shape by the null test (Mod 1, Mod 2, EQ, delay at -314 dB or better); compressor depth and reverb are the two that are not.

## Follow-ups

1. Ranked beans under the epic (section 6).
2. Re-run `tools/lle_parity_census.py` after each LLE merge and after the synth lane lands; the table in the JSON keeps one row per lane and config.
3. Owner decisions that need hardware evidence (OQ20, OQ24, OQ34, OQ42) are listed in section 6.1; this census changes none of them.
4. New unknowns: [OQ68](../OPEN-QUESTIONS.md) (FX install trigger), OQ69 (compressor null depth), OQ70 (synth lane between voice record and tap).

## Reproduce

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-census'
cargo +1.100.0 build --release -p nord-tools --bin lle_golden --bin fx_parity_null -p nord-core --bin ns4
$t = "$env:CARGO_TARGET_DIR\release"
$bk = '.reference\Nord Stage 4 Factory Restore RevK v1.66.ns4b'
# images: a golden directory (FX ORG PNO SMP SY arm boot_log.jsonl, arm/sample.nsmp4, arm/piano.npno)
uv run python tools/lle_parity_census.py run --work C:\tmp\census --images C:\tmp\lledir6 --backup $bk --bin $t --route
& "$t\fx_parity_null.exe" > C:\tmp\census\fxnull.csv
uv run python tools/lle_parity_census.py collect --work C:\tmp\census --out docs\research\data\lle-parity-census.json --fx-csv C:\tmp\census\fxnull.csv --checked 2026-12-20 --base 'main @ 03826a60f'
```

`run` takes about 1 minute per lane and config at 12,000 ticks. The synth probe of section 5 is `lle_engine_run --dir DIR --ticks 2500 --runs 1 --note-on 312:60:100 --boot-log DIR/boot_log.jsonl --volume 127` with `DIR/arm/eeprom.bin` holding the program.
