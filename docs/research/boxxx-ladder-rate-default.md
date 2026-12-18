# Ladder24 law: host-rate independence made the default; the exact pole and the remaining Boxxx gap

- **Checked:** 2026-12-18
- **Sources:** [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md); `tools/synth_validate.py` (17 clips, variant `strip+st+tbl` = the engine default, hardware clips local only) with the new `--extra=<flag>`; `ns4 render-patch` of this branch (release, rustc 1.100.0); the ARM-verified layer level law D87. Numbers only: [data/ladder_rate_default.json](data/ladder_rate_default.json).
- **Question:** can the host-rate defect of the Ladder24 law (D327) be fixed in the default without worsening the 17-clip guard, why does `synth_leaky` get brighter with the exact pole, and what is left of the Boxxx kick gap?

Tags per `.agents/rules/provenance-in-code.md`.

## 1. Result

| # | Finding | Tag |
|---|---|---|
| 1 | **The exact pole fails the guard.** Mean score over the 17 clips (this run, absolute values differ from D327's 4.10 / 4.15, the delta matches): legacy stepping 3.485, default after this change 3.485, exact pole 3.525. `synth_leaky` 0.71 to 1.53, `synth_phat3` 2.67 to 2.54, `synth_80s` 1.35 to 1.35 (RMS +1.8 to +1.5). The 14 other clips are identical to two decimals. | EMPIRICAL |
| 2 | **`synth_leaky` is not a cutoff error.** With the exact pole its bands are sub -1.4, low -1.2, mid +0.3, presence +2.0, brilliance +2.6 dB (relative bands, emulator minus hardware). Lowering the row cutoff factor (`--synth-filter-law` 0.6 / 0.8 / 1.0): score 1.13 / 1.43 / 1.65, but `synth_80s` 3.58 / 2.30 / 1.70 (brilliance -12.4 dB at 0.6): the clips disagree about the cutoff, so it is not the lever. | EMPIRICAL |
| 3 | **The noise layer explains a third of it.** Noise row gain 0.4 / 0.2 / 0.1 (`--synth-p table:noise=g/0/1/0.5/1`): score 1.53 / 1.21 / 1.11, brilliance +2.6 / +1.4 / +1.1. The row was fitted at 0.4 on the defective cutoff (D83: "8 dB too loud at the idle 1.0"), but the ARM word for noise equals the saw's (`P[16] = 0.25`, VERIFIED, [synth-p-writer](synth-p-writer.md) s3), so lowering it has no firmware support. | EMPIRICAL (render), cause ASSUMED |
| 4 | **Nothing flag-shaped closes it.** Exact pole with `--synth-fw-resonance` (no change, resonance 0.04), `--synth-filter-gain` (RMS only), `--synth-fw-env-law` (1.68), `--synth-settled-rates`, `--synth-fw-filter`, `--synth-unison-weights` (1.20, RMS -6.7 to -0.9), noise 0.1 with unison weights (1.08), all stay above the default's 0.71. Sub and low stay at -1.4 / -1.2 in every variant, so the missing term lifts the low end relative to the highs: a filter envelope depth or decay (Leaky Stabs II: Ladder24 2500 Hz, envelope amount 0.74, filter decay 1210 ms, drive 0.33), not a static gain. | EMPIRICAL |
| 5 | **Rate independence can be separated from the level.** The exact pole times `48000 / 2F = 0.553` equals the 48 kHz render of D276, because the legacy stepping is a first order pole at `fs / 2F` of the firmware pole. Default after this change vs legacy stepping at 48 kHz: all 17 clip scores equal to 0.01, RMS equal. | EMPIRICAL |
| 6 | **Rate table** (784 Hz sine through an 800 Hz Ladder24, resonance 0, dB re 48 kHz): legacy stepping -2.29 (44.1 kHz) / 0 / +14.74 (96 kHz); default -0.00 / 0 / +0.01; exact pole -0.00 / 0 / +0.01. Pinned by `default_ladder_law_does_not_depend_on_the_host_sample_rate`. | EMPIRICAL (test) |

## 2. Change

- Default: `SynthLayer::fw_ladder_host_rate` true, pole scale `COMPAT_POLE_SCALE = 48000 / 2F` (EMPIRICAL, the cutoff D276 was accepted at). Opt-out `--legacy-synth-ladder-step`.
- Opt-in unchanged in name: `--synth-ladder-rate` = exact firmware pole (scale 1.0). It is the setting that moves Boxxx's kick to 36 Hz (hardware 41 Hz, D327).
- Decision D328; spec `synth-engine.md`.

## 3. The remaining Boxxx gap (about 8 dB on the kick peak, synth only)

| Candidate | Result |
|---|---|
| Layer level law, squared against linear (5.5 dB) | **Closed: not a candidate.** D87 ran the real handler `0xC011BB48` in the ARM harness (30 synth cases): the word sent to the SY is `(v / 127)^2`, VERIFIED, and the synth layers use the same law as the piano. The "open question" of the decomposition note is answered by D87. |
| Stage oscillators plus P row for a fundamental-only program (6 to 7 dB) | **Open, no firmware evidence.** The saw row is 0.4 (EMPIRICAL, fitted on open filters); a 35 Hz ladder ringing at resonance 0.85 is outside the fit. Changing it needs the recording below. |
| Exact pole (cutoff 36 against 19 Hz, +15.5 dB on the kick) | Available opt-in; blocked from the default by `synth_leaky` (finding 1 to 4). |

**Recording that settles it:** Boxxx layer A alone (B, C and the piano off, arpeggiator off), one key at a time (notes 36, 43, 48), panel level, cutoff and resonance written down, line out in dBFS, then the same with filter envelope amount 0; and Leaky Stabs II layer A alone (noise layer off) with one key and the filter decay at 1210 ms. The first gives the stage and P row level for a ringing low ladder, the second the filter envelope depth that `synth_leaky` needs.

## 4. Implications

1. The sample rate no longer changes the Ladder24 sound; 44.1 and 96 kHz hosts now play the same as 48 kHz.
2. The default stays 0.553 of the firmware pole by an explicit EMPIRICAL constant until `synth_leaky`'s second error is found; then `COMPAT_POLE_SCALE` goes to 1.0 and `--synth-ladder-rate` becomes a no-op.

## 5. Follow-ups

- Find the filter envelope law for `synth_leaky` (hardware clip with a held note, or the ARM filter-envelope words of Leaky Stabs II).
- The recording of section 3.
