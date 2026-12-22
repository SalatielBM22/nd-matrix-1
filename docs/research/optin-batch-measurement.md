# Batch measurement of the ready opt-ins, and #977 before and after

- **Checked:** 2026-12-22, OS v1.66 and factory bank v1.66 (local, never committed), `main` at the base of this branch.
- **Sources:** `crates/nord-tools/src/bin/optin_sweep.rs` over the 384 factory programs (C3 G3 E4 C5, velocity 100, 2 s at 48 kHz, note off at 75 %), `tools/optin_summary.py`, `tools/synth_validate.py`. Variant lists: [main](data/optin-variants-main.txt), [needing the update file](data/optin-variants-update-file.txt).
- **Question:** what does each ready opt-in move against the default, what did the default change of #977 move, and which of this can be judged here?

## 1. What could and could not run

| Check | Ran | Limit |
|---|---|---|
| 384-program sweep | yes | render health and size of change only, not closeness to hardware |
| `synth_validate.py`, 17 clips | 5 of 17 | YouTube refused the 11 Part A clips and `ag_zap_saw` from this container. **The D22 guard was not run.** |
| Controller laws and pedal switches | no signal | the sweep sends no wheel, pedal, volume or bend events, so `firmware-swell-law`, `-volume-law`, `-bend-law` and `synth-sustain-pedal` read 0 changed. That is not evidence that they are safe. |

## 2. #977 default change (no guard at the time)

Default renders of the parent of `566e3529` against `566e3529`: 5 of 384 programs differ (Intense Score, Heart Strings II, Arctic Choir Whl, Breath Pad, Bell Strings), |RMS| at most 0.24 dB, peak at most 0.80 dB, no new clipping, silence, NaN or panic. The GUI sample-load preset of #977 is not on this path and was not measured. **Proposal: keep.**

## 3. Switches without a firmware table

`changed` counts programs whose render differs in any bit. dRMS and peak are absolute changes over the changed programs. Residual is the energy of the difference against the default render.

| Switch | changed | dRMS median / p90 / max (dB) | >0.5 / >1 dB | peak max (dB) | residual median (dB) | new clip / silent / NaN or panic |
|---|---:|---|---|---:|---:|---|
| `fx-compressor-response` | 11 | 0.80 / 1.16 / 1.19 | 8 / 2 | 0.57 | -17.7 | 0 / 0 / 0 |
| `fx-delay-fb-filter` | 144 | 0.02 / 0.16 / 1.94 | 6 / 3 | 2.35 | -28.6 | 0 / 0 / 0 |
| `fx-delay-ping-pong` | 80 | 0.10 / 0.86 / 2.84 | 17 / 7 | 3.65 | -19.5 | 1 / 0 / 0 |
| `fx-compressor-first` | 175 | 0.02 / 1.56 / 8.98 | 40 / 27 | 9.71 | -41.4 | 1 / 0 / 0 |
| `mod1-unit-calls` | 9 | 0.02 / 0.39 / 0.39 | 0 / 0 | 0.34 | -19.2 | 0 / 0 / 0 |
| `pump-clock-law` | 8 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | -62.7 | 0 / 0 / 0 |
| `chorus-ext40` | 49 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | -81.2 | 0 / 0 / 0 |
| `fx-idle-skip` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `fx-defaults-firmware` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `firmware-piano-bus` | 154 | 0.53 / 0.83 / 0.83 | 89 / 0 | 0.85 | -23.5 | 0 / 0 / 0 |
| `piano-slew-fw` | 150 | 14.08 / 17.66 / 19.89 | 147 / 146 | 17.82 | -1.2 | 0 / 0 / 0 |
| `firmware-piano-dyn-comp` | 65 | 0.34 / 1.43 / 2.67 | 23 / 10 | 4.25 | -19.7 | 0 / 0 / 0 |
| `piano-keyup-fw` | 140 | 0.33 / 0.74 / 8.31 | 44 / 3 | 15.89 | -12.4 | 6 / 0 / 0 |
| `firmware-piano-timbre` | 81 | 0.47 / 1.24 / 3.22 | 37 / 15 | 3.41 | -16.9 | 0 / 0 / 0 |
| `firmware-piano-chain` | 154 | 1.56 / 2.48 / 2.65 | 132 / 116 | 2.66 | -13.0 | 22 / 0 / 0 |
| `piano-smp-ring` | 154 | 4.93 / 7.76 / 11.21 | 151 / 144 | 11.21 | -1.0 | 42 / 0 / 0 |
| `firmware-swell-law` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `firmware-volume-law` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `firmware-bend-law` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `measured-laws` | 180 | 0.08 / 0.83 / 12.13 | 36 / 11 | 13.30 | -17.4 | 0 / 0 / 0 |
| `synth-stage3` | 37 | 0.47 / 7.12 / 13.84 | 18 / 14 | 15.51 | -6.8 | 0 / 0 / 0 |
| `synth-unison-weights` | 47 | 1.57 / 6.02 / 6.02 | 31 / 28 | 6.02 | -8.8 | 1 / 0 / 0 |
| `synth-fw-env-law` | 176 | 0.08 / 0.86 / 9.07 | 34 / 14 | 6.12 | -16.5 | 0 / 0 / 0 |
| `synth-filter-gain` | 214 | 2.26 / 5.26 / 7.96 | 166 / 150 | 7.96 | -10.4 | 3 / 0 / 0 |
| `synth-fw-adr-law` | 274 | 0.60 / 1.35 / 14.21 | 154 / 37 | 10.96 | -18.8 | 2 / 0 / 0 |
| `synth-noise-row-oracle` | 22 | 0.00 / 0.51 / 2.94 | 3 / 1 | 2.73 | -31.9 | 0 / 0 / 0 |
| `synth-settled-rates` | 265 | 0.02 / 0.30 / 2.66 | 18 / 7 | 4.67 | -29.4 | 1 / 0 / 0 |
| `synth-fw-filter` | 211 | 0.17 / 1.44 / 12.06 | 65 / 34 | 12.90 | -11.9 | 1 / 0 / 0 |
| `synth-fw-fm` | 24 | 4.44 / 13.73 / 14.72 | 20 / 20 | 15.43 | -1.8 | 0 / 0 / 0 |
| `synth-oracle` | 157 | 2.00 / 7.70 / 7.96 | 116 / 97 | 7.96 | -8.7 | 1 / 0 / 0 |
| `synth-sustain-pedal` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `sample-pitch-fw` | 110 | 0.04 / 0.14 / 0.25 | 0 / 0 | 1.39 | -6.3 | 0 / 0 / 0 |
| `filter-engine-firmware` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `amp-path-firmware` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `amp-path-engine` | 44 | 2.16 / 6.23 / 13.90 | 36 / 27 | 9.03 | 3.0 | 3 / 0 / 0 |
| `organ-level-chain` | 33 | 6.81 / 10.98 / 11.03 | 31 / 27 | 9.54 | -5.3 | 0 / 0 / 0 |
| `organ-level-firmware` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `rotary-drive-scaled` | 11 | 3.46 / 5.38 / 5.63 | 9 / 8 | 5.04 | -9.7 | 0 / 0 / 0 |
| `rotary-drive-unity` | 11 | 4.16 / 6.58 / 6.87 | 9 / 8 | 6.58 | -8.4 | 0 / 0 / 0 |
| `leslie-firmware` | 18 | 4.07 / 11.36 / 12.38 | 15 / 14 | 7.25 | 0.6 | 0 / 0 / 0 |
| `leslie-firmware-ring` | 18 | 9.99 / 16.48 / 21.14 | 17 / 16 | 13.51 | 0.2 | 0 / 0 / 0 |
| `leslie-drive-program` | 18 | 4.07 / 9.39 / 11.36 | 15 / 13 | 7.24 | 0.5 | 0 / 0 / 0 |
| `organ-key-click` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `b3-tail` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |

## 4. Synth clips that could run

`ag_blip_saw`, `ag_blip_square`, `ag_supersaw_0/3/10` with `--ag-extra ladder_rate=1 --ag-extra osc_pre_filter=1`. `fw-env` scores the same as the current default on all five (5.310, 3.290, 6.070, 5.560, 4.930). These clips do not exercise any other switch of this note.

## 5. Switches that need the OS update file

`NS4_WAVE_TABLES` set to the v1.66 update; baseline `--no-synth-wave-bank`. Without the file these switches fall back to the model, so a default flip would change nothing for a user who has not supplied it.

| Switch | changed | dRMS median / p90 / max (dB) | >0.5 / >1 dB | peak max (dB) | residual median (dB) | new clip / silent / NaN or panic |
|---|---:|---|---|---:|---:|---|
| `b3-wheel-law` | 20 | 0.01 / 0.02 / 0.05 | 0 / 0 | 0.03 | -41.5 | 0 / 0 / 0 |
| `farfisa-processor` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `b3-percussion-gain` | 6 | 1.45 / 1.61 / 1.61 | 4 / 4 | 1.60 | -15.0 | 0 / 0 / 0 |
| `b3-percussion-envelope` | 6 | 1.46 / 1.67 / 1.67 | 4 / 4 | 1.69 | -14.8 | 0 / 0 / 0 |
| `b3-bass-processor` | 20 | 1.36 / 5.50 / 6.27 | 18 / 12 | 3.40 | -7.4 | 0 / 0 / 0 |
| `b3-bass-exact` | 0 | 0.00 / 0.00 / 0.00 | 0 / 0 | 0.00 | - | 0 / 0 / 0 |
| `b3-processor` | 20 | 1.96 / 4.42 / 4.57 | 16 / 15 | 5.03 | 3.3 | 0 / 0 / 0 |
| `synth-wave-bank` | 12 | 0.72 / 1.68 / 13.25 | 6 / 4 | 13.67 | -10.1 | 0 / 0 / 0 |

`farfisa-processor` and `b3-bass-exact` read 0 because they need a companion switch (`--tone-source farfisa`, the Bass stage) that this list did not set. They were not measured.

## 6. Native against the emulator (LLE), full sound

`lle_engine_run --fx-routing firmware` (D482) with each program booted from an EEPROM image, one note (60, velocity 100, on at 42 ms, off at 292 ms, 0.5 s); the native side is `fx_native_render` with the program as stored (wet) and with every per-layer effect off (dry). `tools/lle_native_fx.py` normalises both sides by level.

| Program | native | third-octave gap to LLE (dB) | tail after key up (dB) | L/R correlation |
|---|---|---:|---:|---:|
| B3 Old Forest | LLE | - | -12.1 | +0.918 |
| | wet | 5.90 | -13.0 | +0.968 |
| | dry | 6.16 | -94.1 | +1.000 |
| Vintage Vox J3 | LLE | - | -12.7 | -0.323 |
| | wet | 4.37 | -23.2 | +0.588 |
| | dry | 9.88 | -104.8 | +1.000 |
| Farfisa II | LLE | - | -18.7 | +1.000 |
| | wet | 7.86 | -17.4 | +1.000 |
| | dry | 14.27 | -106.4 | +1.000 |
| Smooth Lead (synth) | LLE | - | -1.9 | +0.991 |
| | wet | 7.30 | -3.8 | +1.000 |
| | dry | 7.38 | -3.7 | +1.000 |

- On the three organ programs the render with effects is closer to the LLE than the dry one, in colour, tail and width. Smooth Lead, whose only effect is reverb, shows no real difference (0.08 dB, tails within 0.1 dB): the measurement cannot tell there, which fits the reverb not receiving the signal.
- `--fx-reverb 3` gives the same host audio as `off` (equal host digests): under this routing the organ takes the ungated input and the program reverb never receives it ([lle-fx-routing](lle-fx-routing.md) s3). The LLE tail therefore comes from something else in the recalled program; which effect was not identified.
- One note per program, one synth program, routing partly ASSUMED, level not compared. This does not rank single effects and supports no default change.

## 7. Proposal per switch

**No default changes here.** The D22 guard (17 clips) has not run, so every "candidate" below is conditional on it and on the owner's word.

| Switch | Proposal | Reason |
|---|---|---|
| `fx-delay-fb-filter` | candidate | VERIFIED filter (D485); 144 programs, at most 1.94 dB, no new clip |
| `fx-delay-ping-pong` | candidate, one regression | VERIFIED matrix (D486); Program/Bank F/Synth Clarinet newly clips |
| `chorus-ext40` | candidate | VERIFIED null against the oracle ([fx-chor5-ext40](fx-chor5-ext40.md)); residual -81 dB; CPU cost not measured |
| `b3-wheel-law` | candidate | VERIFIED ARM law (D500); at most 0.05 dB; needs the OS update file |
| `b3-percussion-gain`, `b3-percussion-envelope` | candidate, needs organ clips | VERIFIED firmware values (D289, D465); about 1.5 dB on 6 programs; need the OS update file |
| `fx-compressor-response` | keep opt-in | words VERIFIED, the role of value 1 is ASSUMED (D362) |
| `fx-compressor-first` | keep opt-in | position ASSUMED; one new clip |
| `mod1-unit-calls` | keep opt-in | pass structure per unit ASSUMED (D186) |
| `pump-clock-law` | keep opt-in | clock link EMPIRICAL, 32-beat span ASSUMED (D316) |
| `fx-idle-skip`, `fx-defaults-firmware` | no case | 0 programs changed |
| `firmware-piano-bus` | keep opt-in | moves away from the verified path (D280) |
| `piano-slew-fw`, `firmware-piano-chain` | keep opt-in, **owner earlier preferred off by ear** | 14 dB median shift; 22 new clips with the chain |
| `piano-smp-ring` | keep opt-in | measurement mode; 42 new clips |
| `firmware-piano-dyn-comp`, `piano-keyup-fw`, `firmware-piano-timbre` | keep opt-in | LLE-only evidence (D450); ASSUMED unit mapping (D226, 6 new clips); EMPIRICAL family choice (D209) |
| control laws, `synth-sustain-pedal` | not measured | the sweep sends no such events |
| `synth-*` (stage3, unison weights, filter gain, env law, ADR law, noise row, settled rates, filter, FM, oracle), `measured-laws` | keep opt-in | known guard failures or ASSUMED / EMPIRICAL parts (D178, D210, D237, D305); the 5 clips that ran cannot clear them |
| `sample-pitch-fw` | keep opt-in | root and sample-rate fields ASSUMED |
| `amp-path-*`, `organ-level-*`, `rotary-drive-*`, `leslie-*`, `filter-engine-firmware`, `organ-key-click`, `b3-tail` | no change | alternatives to the default or already the default |
| `b3-processor`, `b3-bass-processor`, `synth-wave-bank`, `farfisa-processor`, `b3-bass-exact` | keep opt-in | clip score unchanged (D288), cost (D71), one boot table (OQ22), not measured |

Firmware reverb, which the owner once preferred off by ear, is already the default since D410 and was not part of this measurement.

To run the guard where the clips are:

```bash
python tools/synth_validate.py run --video PartA.webm --backup factory.ns4b --workdir work --ag-dir wavs --out result.json
```

`synth_validate.py` takes switches through `--extra=<flag>` (Part A) and `--ag-extra key=value`.

## Implications

- Four FX and organ candidates have VERIFIED mappings; none can be flipped before the Part A clips run.
- #977 needs no action.

## Follow-ups

- Run the guard for the candidates on a machine with the clips.
- Measure the controller laws with a sweep that sends those events.
