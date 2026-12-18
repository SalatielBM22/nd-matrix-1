# Firmware parity audit of the default-off synth laws (D327)

- **Checked:** 2026-12-18
- **Sources:** `tools/emu_vs_hw.py --confirmed-only` over the 17 synth, pad and organ segments of Part A (`_zksT69H30c`) with each law on top of the D326 default; [default-flip-audit](default-flip-audit.md), [synth-env-level-link](synth-env-level-link.md), [synth-env-pass-period](synth-env-pass-period.md), D200, D207, D210, D212, D214, D317, D326. Numbers: [data/firmware_laws_guard.json](data/firmware_laws_guard.json).
- **Question:** which laws bundled in `--synth-fw-env-law` and the other default-off firmware laws are oracle VERIFIED and which are only fitted, and which VERIFIED ones can be the default under the D22 guard (mean score not worse, no validated clip worse by more than 0.3, no program breaks)?

## 1. Classification

| Law (flag) | Oracle VERIFIED | Fitted / ASSUMED | Default now |
|---|---|---|---|
| Cutoff LFO law (`fw_lfo_law`, part of `--synth-fw-env-law`) | `128 amount lfo` semitones, 12 rows within 0.01 st (D207) | LFO output full scale 0.5 (EMPIRICAL on Dual Gates and `filter_bank`) | **yes (D326)** |
| Filter envelope depth (`--synth-fw-env-law`, `127 amount level` semitones) | law within 0.5 % in `R`, level link 20 rows within 0.002 st (D200, D236) | none left in the law itself | no: guard fails |
| ADR law (`--synth-fw-adr-law`) | attack index 256 of 256 rows, sustain 0.5 on the chain (D210) | audible sustain level ASSUMED | no: guard fails |
| Settled envelope rates (`--synth-settled-rates`) | installer words 129 of 129 (D212) | pass period of two frames (fitted, D237) | no: guard fails |
| Firmware filter chain (`--synth-fw-filter`) | stage laws per type | unit `2 / 1.971` = 1.0147 ASSUMED, type factors EMPIRICAL | no: guard fails |
| Resonance position (`--synth-fw-resonance`) | 128 of 128 knobs (D214) | none | yes (D223) |
| Resonance pass smoother (`--synth-res-smooth`) | `w9 <- 0.995 w9 + 0.005 w` against the oracle (D317) | none | **yes (D327)** |

## 2. Guard on the 17 hardware segments (score, lower is better; baseline = D326 default)

| Variant | mean | segments worse by more than 0.3 | verdict |
|---|---|---|---|
| default | 2.595 | | |
| `--synth-res-smooth` | 2.595 | none (all 17 identical) | **flip** |
| `--synth-fw-adr-law` | 2.875 | `synth_filterbank` 3.00 to 3.42, `synth_sineplk`, `super_lp24_oopad`, `synth_12db` 1.50 to 2.61, `synth_leaky` 0.69 to 1.64 | stays opt-in |
| `--synth-settled-rates` | 2.696 | `synth_sineplk`, `super_lp24_oopad`, `synth_12db` | stays opt-in |
| `--synth-fw-filter` | 3.716 | 10 segments (`synth_lead` 0.64 to 4.17, `synth_megaline` 2.89 to 6.25, ...) | stays opt-in |
| `--synth-fw-env-law` | 3.053 | `synth_lead` 0.64 to 3.40, `synth_silkpad` 1.69 to 4.41, `synth_horizon` and `super_lp24_horizon` 1.43 to 3.19 | stays opt-in |
| envelope + ADR + settled | 3.393 | 8 segments | stays opt-in |
| all five | 3.219 | 8 segments | stays opt-in |

The smoother is identical on every clip because the clips move no resonance knob: it only shapes a change of the resonance, so the guard cannot tell it apart; the evidence for it is the oracle row (D317), the guard shows it does no harm. Program sweep of the smoother (384 programs, 4 notes x 2 s, default against `--legacy-synth-res-smooth`): see s3.

## 3. Program sweep of the smoother

`lfo_law_sweep --flag --legacy-synth-res-smooth --frames 96000`: **0 of 384 programs change** (peak and RMS equal to the last bit), 0 NaN / Inf, 0 silent, 0 panics. With constant knobs the smoother sits at its target, so the flip changes only a live knob move (the smoothing time of 0.995 per pass is the firmware's).

## 4. Why the VERIFIED laws still fail

The laws match the oracle; the chain around them does not yet match the hardware (D236 closed the level link, so the "ASSUMED level link" of the D223 audit is no longer the cause). The pattern: the envelope law hurts exactly the clips with a SUPER or LP12 filter (`synth_silkpad`, `synth_horizon`) and the lead whose cutoff is set by a fitted P factor, so the suspect is the per-type filter input gain and the fitted P-table cutoff factors, which were tuned with the old envelope depth ([synth-validation](synth-validation.md) s7). Closing that needs a reference that is not a lossy video: the LLE render of the three programs ([OQ57](../OPEN-QUESTIONS.md)).

## Implications

1. The default engine now plays every VERIFIED law whose switch leaves the validated clips unchanged: cutoff LFO law, resonance position, resonance smoother, Ladder law, Env To Pitch, LP24 FX.
2. The envelope law, ADR law, settled rates and the firmware filter stay opt-in, each with its blocking clip named above.

## Follow-ups

- Re-fit the P-table cutoff factors under the firmware envelope law, then re-run this guard (OQ57).
- LLE reference render of `synth_lead`, `synth_silkpad`, `synth_horizon`.
