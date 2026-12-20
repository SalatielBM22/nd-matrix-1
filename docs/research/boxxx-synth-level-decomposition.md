# Boxxx (A:28) synth level gap: a host-rate defect of the Ladder24 law (found, opt-in fix) plus the stage oscillator row; not the layer or bus gain

- **Checked:** 2026-12-18
- **Sources:** [ref-video-z0uqu](ref-video-z0uqu.md) s4.1 to s4.3 (hardware clip, `z0UQuhlwkWI` 365 s for 30 s, local only); `ns4 render-patch` of this branch (release); `Program/Bank A/Boxxx.ns4p` of the v1.66 backup with program edits (same method as `tools/emu_vs_hw.py` `edits`); code read: `synth/render.rs`, `engine/mix.rs`, `synth/fw_ladder_law.rs`, `synth/p_table.rs`. Numbers only: [data/boxxx_synth_level_decomposition.json](data/boxxx_synth_level_decomposition.json).
- **Question:** why is the native synth section of Boxxx (and Dual Gates) 20 to 30 dB under the hardware, and is there a code defect in the layer level law, the filter envelope depth, the pattern gate or the amp envelope?

Tags per `.agents/rules/provenance-in-code.md`. No code and no default changed (D22). All render numbers are one program, one render each; the hardware numbers are one lossy clip.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Not the layer level law, not the bus, not the arp gate.** The layer gain `(v/127)^2` (D87, `synth_layer_law`) is VERIFIED against the ARM and applies to the piano the same way; an unfiltered saw at level 1.0 reads the same on notes 43 and 60 (-36.2 dBFS, filter on or off). The gate pattern and the arp period match (s4.1). | VERIFIED (law), EMPIRICAL (renders) |
| 2 | **The hardware kick is a real 41 Hz thump.** In the 30 s clip the sub-150 Hz envelope peaks at -7.4 to -10.7 dBFS every 0.535 s, the spectrum of the 270 ms after each peak peaks at 40.7 Hz, and the envelope falls 13 dB in 50 ms and 22 dB in 100 ms. | EMPIRICAL (one clip) |
| 3 | **The default render of layer A (one note, arp off) peaks at 20 Hz and 0.007 (-43 dBFS), 26 dB under the legacy chain's 33 Hz thump (peaks 0.0071 and 0.1492 = 26.5 dB, first 50 ms RMS -48.1 and -21.8 dBFS = 26.3 dB) (peak 0.15, first 50 ms RMS -21.8 against -48.1 dBFS).** The thump frequency and shape of the legacy chain are close to the hardware (33 against 41 Hz); the default has no thump. | EMPIRICAL |
| 4 | **Two default-on pieces carry the whole gap on this program** (first 50 ms RMS, single note, s3): stage oscillators with the per-wave P-table row (`--no-synth-stages --synth-p off`): **+13.5 dB**; the Ladder24 firmware cutoff law (`--no-synth-ladder-law`, D276) on top: **+16.3 dB** and the peak moves 20 to 33 Hz. Together +29.8 dB, which is the size of the 30 dB gap of [ref-video-z0uqu](ref-video-z0uqu.md) s4.1. | EMPIRICAL |
| 5 | A bare saw at level 1.0 reads -36.2 dBFS (peak 0.0626 = 0.25 x 0.25) in the default chain and -11.7 dBFS (peak 0.42) in the legacy chain: the default saw is 24.5 dB lower before any filter. The P-table saw row is 0.4 and the voice constant is 0.25 (`render.rs`, `p_table.rs`); both were fitted on programs whose filter is open (lead, pad clips), so an oscillator row cannot be right for a fundamental-only program such as a 35 Hz ladder kick. | EMPIRICAL (render), cause ASSUMED |
| 6 | **Firmware laws that are default off move it a lot but do not make a thump:** `--synth-fw-adr-law` +21.5 dB total, `--synth-fw-env-law` +17.2, `--synth-fw-filter` +14.8 on the 10 s held-chord render. With `--synth-fw-adr-law` alone the held keys sustain at half level (the ASSUMED decay stop at 0.5) and the 20 to 120 Hz band reads -39.7 dBFS (default -62.4): the gain is mid band sustain, not the kick; with `--synth-fw-adr-law --synth-fw-filter` together the low band is -64.0 dBFS. `--synth-oracle`, `--synth-fw-resonance`, `--firmware-all`, `--synth-p oracle`, `--synth-settled-rates` move < 1 dB. | EMPIRICAL |
| 7 | Layer A parameters react as expected: resonance 0.5 / 0.7 / 0.85 / 1.0 give -52.3 / -49.9 / -48.1 / -45.9 dBFS in the first 50 ms, filter env amount 0 / 0.58 / 1.0 give -65.4 / -48.1 / -35.6. The signal is not lost in a path; it is small at the source. | EMPIRICAL |

### 1.1 Defect found (follow-up, same day)

| # | Finding | Tag |
|---|---|---|
| 8 | **The default Ladder24 law path depends on the host sample rate.** `pole_hz_of_position` is written for the stage rate `2F = 86,804.69 Hz` but the ladder is stepped once per host sample with the rows unchanged, so the cutoff is `fs / 2F` of the panel: 0.55 at 48 kHz (a 35 Hz knob plays at 19 Hz, the 20 Hz peak of s3), 0.51 at 44.1 kHz. A 784 Hz sine through an 800 Hz Ladder24 layer is **14.7 dB lower at 48 kHz than at 96 kHz** (`law_without_rate_matching_depends_on_the_host_sample_rate`); the pole-matching control is rate independent. The panel-to-pole law itself is right (knob 16: 34.6 Hz panel, 32.7 Hz pole). | measured (tests), arithmetic VERIFIED |
| 9 | **Opt-in fix `--synth-ladder-rate`** (`SynthLayer::fw_ladder_rate`, D336): pole of the firmware position matched at the host rate. Boxxx layer A, held note 43, arp on, kick peak under 150 Hz: default -45.7 dBFS and 24 Hz, with the fix **-30.2 dBFS and 36 Hz** (+15.5 dB), with stages and P row off as well -22.6 dBFS, `--legacy-all` -14.2 dBFS and 32 Hz; hardware -7.8 dBFS and 40.7 Hz; period 0.536 s everywhere (hardware 0.535). | EMPIRICAL |
| 10 | **Hardware clips, Ladder24 programs (Part A):** score `synth_phat3` 2.46 to 2.36, `synth_80s` 1.26 to 1.22, `synth_leaky` 1.28 to **2.21**; RMS delta `synth_80s` -22.3 to -7.4, `synth_leaky` -12.8 to -3.0. D276 accepted the law (leaky 1.93 to 1.28) with the 0.55 cutoff in place, so the leaky clip was fitted against the defect. Boxxx whole clip 5.43 to 5.34, synth only -30.5 to -26.2 dB (-21.6 with stage oscillators and P row off). | EMPIRICAL |
| 11 | **Still open: about 15 to 20 dB.** After the fix and with stages and P row off the Boxxx kick is 14.8 dB under the hardware (-22.6 against -7.8) with a held note at velocity 100; layers B and C and the performer's real notes and velocities are not in that number. The stage oscillator level for a fundamental-only program (7.6 dB, row 0.4 and stage) is the next candidate. | EMPIRICAL |

D22: the exact pole is not made the default (`synth_leaky` gets worse); the rate dependence itself is fixed in the default at the old 48 kHz cutoff by D337, see [boxxx-ladder-rate-default](boxxx-ladder-rate-default.md).

### 1.2 Whole clip with the video-confirmed keys, the law range, the guard, Dual Gates (same day)

| # | Finding | Tag |
|---|---|---|
| 12 | **Whole 30 s clip, absolute (hardware: total -16.0, 20 to 120 Hz -20.0, 120 to 400 Hz -23.4 dBFS).** default -24.6 / -29.4 / -27.7; `--synth-ladder-rate` -24.6 / -29.2 / -27.7; `--no-synth-ladder-law` -24.6 / -29.3 / -27.7; `--no-synth-stages --synth-p off` -24.6 / -29.2 / -27.7; both off with no law -22.6 / -25.0 / -27.7; `--legacy-all` -20.5 / -26.3 / -24.6. With the real keys the sub gap is 9 dB, not the 25 dB of the Transkun run, and the piano hides the synth: the full-mix numbers barely move. Gap score: default 5.40, rate 5.38, legacy 2.59. | EMPIRICAL |
| 13 | **Kick peaks (sub-120 Hz envelope, after 10 s, 37 hardware kicks at -9.0 dBFS).** Full mix default -23.2 dBFS, `--legacy-all` -14.2, no stages / P row / law -12.6. Synth only: default has **no** kick above -30 dBFS; rate -29.0 (20 kicks); rate with stages and P row off -23.0 (31 kicks); with the legacy linear layer law as well -24.1 and -17.4. Hardware kicks play through the whole 30 s; the emulator ones start after about 10 s because the first keys are not in the confirmed stream. | EMPIRICAL |
| 14 | **The law is right at Boxxx's knob.** Pole over panel for knobs 0 to 117 (`pole_over_panel_by_knob` in the JSON): 0.94 at knob 12 to 16, 0.95 at 20, 1.03 at 100; it leaves 0.93 to 1.05 only for knobs 2 to 11 (minimum 0.72 at knob 6, where the ramp reaches 0) and 105 to 117 (1.20 at 117). Knob 16 is fine, so the defect of 8 is the rate, not the law table. Pinned by new test points in `fw_ladder_law.rs`. | VERIFIED (arithmetic on the committed row 2 table) |
| 15 | **The ladder resonates in the firmware model.** Small-signal shaper slope 6, `kf = row4 q / 4`: the loop self-oscillates for q above 0.67. A sustained note with resonance 1.0 and filter env 0: default RMS -46 to -51 dBFS, with `--synth-ladder-rate` -19 to -28 dBFS at 37 Hz (bounded by the shaper). Boxxx has resonance 0.85, so the thump is a firmware ringing ladder, which the default (pole at 19 Hz) did not excite. | EMPIRICAL (renders), model VERIFIED |
| 16 | **Regression guard (D22).** Only Ladder24 clips change (`law_changes_only_the_ladder_model`): `synth_phat3` 2.46 to 2.36, `synth_80s` 1.26 to 1.22, `synth_leaky` 1.28 to 2.21. Over the 17 clip set that is +0.046 on the mean score (4.10 to 4.15): **the bar "mean must not get worse" fails, so the fix stays opt-in.** Variants tried on the three clips: `--synth-fw-env-law` (80s 1.08, leaky 2.35), `--synth-fw-filter` (phat3 2.21, 80s 1.61, leaky 2.19), `--synth-settled-rates` (leaky 2.30), dropping the per-wave cutoff row factors (80s 1.58): none brings leaky back, it is brighter by 4 dB at 3 to 8 kHz once the cutoff is right, so its filter envelope depth or SHAPE row needs a re-fit. | EMPIRICAL |
| 17 | **Dual Gates (A:17), same flags:** `--synth-ladder-rate` is bit identical to default (Lp24 and SuperSaw, no Ladder24); score default 18.79, no stages and P row off 21.38, `--legacy-all` 12.48, `--synth-fw-adr-law` 19.60. Its cause is the cutoff LFO law (session `dual-gates-dark`, PR 946), not the Ladder24 law. | EMPIRICAL |

Remaining Boxxx gap (kick peak, synth only, best variant -17.4 against -9.0 dBFS, with the piano and the first 10 s of keys not in the comparison): 8 dB, of which the stage oscillator and P row are 6 to 7 dB and the layer level law (squared against linear, an open question in the spec) 5.5 dB.

## 2. What was read in the code (layer law, bus, envelopes: no defect; the filter rate: defect, 1.1)

| Item | Result |
|---|---|
| Layer level (`engine/mix.rs`) | `layer_gain(level, synth_layer_law)` = `level^2`, times `program_gain`; Boxxx A is 0.5276 so 0.278. Same code path as the piano (`piano/downstream.rs`). |
| Voice gain (`synth/render.rs`) | `amp_env x amp_vel x gain x 0.25 x type_gain`; `0.25` is the oracle oscillator stage constant (spec s "Oracle level of the table rows", VERIFIED 0.1 dB). |
| Amp envelope | decay 340 ms, default chain stale rate tables (`LEGACY_TABLES`), sustain 0 (D237 keeps them for the clip score). With `--synth-fw-adr-law` the sustain is 0.5. |
| Filter env depth | default `2^(amount x 8 x level)`: 4.7 octaves at 0.5827; the firmware law is 127 x amount semitones (6.2 octaves). `--synth-fw-env-law` adds 17 dB on held notes but no thump. |
| Arp gate | period matches the hardware (s4.1); layer A has the pattern off. |

## 3. Decomposition (one note 43, arp off, filter env as the program, RMS of the first 50 ms in dBFS, from the JSON)

| Variant | 0-50 ms | 50-150 ms | peak Hz |
|---|---|---|---|
| default | -48.1 | -55.9 | 20 |
| `--no-synth-stages --synth-p off` | -34.6 | -46.3 | 20 |
| ... and `--no-synth-ladder-law` | -18.3 | -26.5 | 33 |
| `--synth-chain legacy` | -21.8 | -25.5 | 33 |
| `--legacy-all` | -17.1 | -19.7 | 33 |

## 4. What this does and does not show

- It locates the gap (oscillator stage and P-table row, Ladder24 cutoff law at a 35 Hz knob, both defaults), it does not say which one is wrong against the hardware. The Ladder24 pole test of `tests_fw_ladder_law.rs` covers knobs 20 to 117 (ratio 0.93 to 1.22); Boxxx sits at knob 16, below the tested range, and there is no firmware or hardware number for a ladder ping at that position. The `--no-synth-ladder-law` result is therefore a question, not a verdict.
- The default is fitted on programs with open filters. A low resonant ladder program is outside the fit range, which is consistent with Dual Gates (Lp24 131 and 156 Hz) also being quiet and dark; not rendered here.
- The LLE synth lane is silent ([golden-audio](golden-audio.md) s7, s8), so no firmware level exists for a synth layer; every statement is native against one video clip.
- The kick spectrum of the clip includes the electric piano; the 41 Hz peak is below the piano's useful range, so it is attributed to the synth (ASSUMED).

## 5. Implications

1. The rate defect is real (a rate-dependent tone level is wrong whatever the clips say); the fix is opt-in because `synth_leaky` gets worse (D336, owner to decide). The stage oscillator row stays recorded, not applied (D22).
2. A change only for low-cutoff Ladder24 / resonant programs would need a hardware number for them.

## 6. Follow-ups

- **The recording that settles it:** Boxxx layer A alone (layers B, C and the piano off, arpeggiator off or one key), one key at a time, with the panel level, cutoff and resonance written down, and the same with filter envelope amount 0 (a plain 35 Hz ladder). Level in dBFS from the line out. One or two minutes.
- Owner: flip `--synth-ladder-rate` to default? (`synth_leaky` 1.28 to 2.21, `synth_80s` and `synth_phat3` better, RMS gaps of the Ladder clips close by 10 to 15 dB.) A leaky re-fit of the filter envelope depth is the likely partner.
- Find the remaining 15 dB: the stage oscillator and P row for a fundamental-only program, layers B and C, the real velocities.
- Render the same decomposition for Dual Gates (A:17).

## 7. Reproduce

```powershell
ns4 backup "Nord Stage 4 Factory Restore RevK v1.66.ns4b" --extract "Program/Bank A/Boxxx.ns4p" orig.ns4p
ns4 convert orig.ns4p --to-json orig.json   # edit: global.section_enable_i=1, synth.layer_b/c.enabled=false, synth.layer_a.arp_enabled=false
ns4 convert edited.json --to-ns4p edited.ns4p
ns4 render-patch edited.ns4p --wav out.wav --notes 43 --frames 48000 --hold 40000 --velocity 100 [--no-synth-stages --synth-p off] [--no-synth-ladder-law] [--synth-chain legacy]
```
