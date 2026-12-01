# Synth filter open facts: stage unit, LFO and strip words, Ladder24 law, SUPER LP24 4.4

- **Checked:** 2026-12-01
- **Sources (local, never committed):** ORG core 2 image in `sharc-org` (`--trace PC:PC`), live ARM stream replay into core 2 (`sharc-sys --msg-script`, `--tap`, `arm_dsp_live.py`, core 2 alone and core 2 plus PNO core 1) on the factory program A:27 4 Osc Funk Bass; the Part A video clips (`tools/emu_vs_hw.py`, 12 synth and layered clips, one build, variants default / `--synth-ladder-law` / `--synth-stages`); `ns4 render-patch` for A:36 Aeon Pad Whl, A:16 Horizon Whl, A:27 4 Osc Funk Bass. Committed inputs: [synth-ladder-coef-table.csv](data/synth-ladder-coef-table.csv), [synth-cutoff-env-oracle.csv](data/synth-cutoff-env-oracle.csv), [synth-stage-calls.csv](data/synth-stage-calls.csv). Builds on [synth-filter-type-corners](synth-filter-type-corners.md), [synth-cutoff-voice-law](synth-cutoff-voice-law.md), [synth-filter-links](synth-filter-links.md), [synth-super-lp24-clips](synth-super-lp24-clips.md).
- **Question:** The fitted synth filter factors (LP12 / BP 1.4, Ladder24 0.8, SUPER wave 0 on LP24 4.4, the `2F` unit) absorb five facts that were open in OQ22: (1) stage calls per frame, (2) LFO scale in the corner and resonance word, (3) strip words 10, 20 and `W28` under envelope and modulation, (4) the Ladder24 ARM word to position law, (5) which of these explains the 4.4.

Tags follow `.agents/rules/provenance-in-code.md`. All firmware numbers below are derived values; no firmware bytes are stored (D20, D128).

## 1. Short answer

| # | Fact | Result | Tag |
|---|---|---|---|
| 1 | Stage unit | The stage runs at `2F` (86,804.69 Hz): 16 calls per pass with 4 samples per call, pass = 2 DSP frames, for all six entries with a sounding voice word. The unit of display over `fc = 2F atan(R) / pi` is **1.000** on the 20 oracle base rows (knob <= 114), not 1.0147: the 1.0147 came from a probe whose voice word carried +25 cent | VERIFIED (calls, base rows); pass = 2 frames VERIFIED for PNO core 1 (D237), ASSUMED for the other chips (D266) |
| 2 | LFO scale | The ARM depth word arrives as designed (`amt / 127 * 0x40000000`, common word 3); the running LFO stage output never swings with the stream the harness feeds core 2 (it creeps to 0.25 and stays), so the running scale is **not measurable here**. The rate word goes to core 1 `DM(0xB00F8)`, which no coupling in the harness turns into a running LFO. Size on A:27: at most about 1.5 semitone | VERIFIED (word); not measured (running scale) |
| 3 | Words 10, 20, `W28` | `W28` equals the pass smoother `w10 <- 0.995 w10 + 0.005 target` with `target = 128 knob / 127` to 0.0002 index through key, envelope and LFO depth on the live A:27 stream; the envelope and key terms enter the cutoff index sum only (`R`), not the resonance position | VERIFIED (live run) |
| 4 | Ladder24 law | The pass maps the ARM word `(knob - 52) << 24` to the **linear ramp** `R = 0.36083 + 0.0079301 (knob - 52)`; the ladder reads it as its position `p`, and rows of the 129-entry coefficient table give the section pole. Pole over panel `13.75 * 2^(knob / 12)` is 0.947 (knob 20), 0.974 (52), 1.000 (80), 1.034 (100), 1.198 (117). The fitted 0.8 is **not** the cutoff law | VERIFIED (table [synth-ladder-law.csv](data/synth-ladder-law.csv), `tools/synth_ladder_law.py --check`) |
| 5 | SUPER LP24 4.4 | Derived total is the unit 1.0 against fitted `0.45 * 4.4 = 1.98`, about 2x too high; the grid optimum on A:16 is 2.2547 (gap 0.99 against 2.31) | VERIFIED (derivation), EMPIRICAL (clip) |

## 2. Stage unit (item 1)

`sharc-org --trace PC:PC` with a voice word in the slot controller (`DM(0xC1DCC)`): calls of each stage entry per pass.

| Stage | entry | calls per pass |
|---|---|---|
| LP12 | `0x1253BD` | 16 |
| LP24 | `0x12566E` | 16 |
| Ladder24 | `0x12549D` | 16 |
| type 3 | `0x1257B2` | 16 |
| BP | `0x125913` | 16 |
| HP | `0x125A50` | 16 |

Same as the committed D121 count ([synth-stage-calls.csv](data/synth-stage-calls.csv)); re-measured with the voice word on 2026-12-01 (throw-away script, not committed). Two independent lines fix `2F`:

1. The in-tune oscillator advances `note / (2F)` per stage sample (D116 [synth-super-lp24-clips](synth-super-lp24-clips.md) s7).
2. The panel cutoff grid equals the oracle base corner at `2F`: the 20 base rows of `synth-cutoff-env-oracle.csv` with knob <= 114 give display / `(2F atan(R) / pi)` = 1.000 to 0.003 %. Test `synth::fw_filter_law::tests::oracle_base_rows_give_the_unit_one_at_two_f`; constant `UNIT_2F_BASE = 1.0`.

The earlier unit `UNIT_2F = 1.0147` stays in the code because `--synth-fw-filter` (D121) was scored with it; it is the `1.971 / 2` ratio of a probe whose voice word was +25 cent off, not a stage property. Pass = 2 frames: VERIFIED against 128 envelope knobs and pitch for PNO core 1 (D237); the other chips keep the D266 caveat.

## 3. LFO and strip words (items 2 and 3)

Live replay of A:27 4 Osc Funk Bass into core 2 (and into core 2 plus PNO core 1): the ARM stream is identical in both runs.

| Quantity | Result |
|---|---|
| LFO depth word (common word 3) | `amt / 127 * 0x40000000` arrives; LFO term in the cutoff sum = `512 depth lfo` index units |
| LFO stage output | creeps to 0.25, never swings; rate words `0x1388`, `0x1aaa00`, `0x1600`, `0x152a00` all go to `DM(0xB00F8)` on core 1 at pass 0 |
| `W28` against `0.995 w10 + 0.005 target` | max difference 0.0002 index, with key, envelope and LFO depth live |
| Envelope term | `127 F-4` in the cutoff index sum, `F-4` = level times amount |

Consequence: the resonance position stays `128 knob / 127` (D121, D223) under modulation, so the position law is complete; the running LFO scale into the cutoff is the one number not measured (a running LFO needs core 1's rate path, which no harness coupling produced). Funk Bass has a filter LFO of at most about 1.5 semitone; Aeon Pad and Horizon have none, so this item explains none of the three differences.

## 4. Ladder24 law (item 4)

`ladder_position_of_hz(hz) = ramp(knob_of_hz(hz))` and the section pole at `2F ln(1 / -c) / (2 pi)` with `c` the interpolated row 2 coefficient. Full table: [synth-ladder-law.csv](data/synth-ladder-law.csv) (generator `tools/synth_ladder_law.py`, test `tools/tests/test_synth_ladder_law.py`, Rust `synth/fw_ladder_law.rs`).

| Knob | panel Hz | position | pole / panel | -3 dB corner / panel |
|---|---|---|---|---|
| 20 | 43.7 | 0.107 | 0.947 | 0.416 |
| 52 | 277.2 | 0.361 | 0.974 | 0.424 |
| 80 | 1,396.9 | 0.583 | 1.000 | 0.435 |
| 100 | 4,434.9 | 0.742 | 1.034 | 0.447 |
| 117 | 11,839.8 | 0.876 | 1.198 | 0.488 |

The pole follows the panel exponent to a few percent, so no 0.8 exists in the stage; the ladder -3 dB corner sits at 0.42 to 0.49 of the panel, which is why a ladder rendered with the pole-matching `LadderCoefs::from_r` (host Hz = pole) and the 0.8 type factor reads close to the hardware only by accident. Opt-in `--synth-ladder-law` (`SynthLayer::fw_ladder_law`) feeds the ladder the firmware position and uses type factor 1.0 on that layer. Clip rescore (gap score, lower is better, same build, 12 clips): the 12-clip mean is **2.393 default, 2.353 `--synth-ladder-law`**; only the three Ladder24 clips move.

| Clip | default | `--synth-ladder-law` |
|---|---|---|
| `synth_phat3` (3 x Pure Saw Ladder24) | 2.28 | 2.46 |
| `synth_80s` (MULTI Ladder24) | 1.27 | 1.26 |
| `synth_leaky` (saw + noise Ladder24, filter-env stab) | 1.93 | 1.28 |
| other 9 clips | unchanged | unchanged (bit-identical) |

The baseline mean is 2.39 here, not the 2.18 of D108: that rescore predates the resonance default (D223) and other changes; the comparison that matters is the same build, and the law does not worsen the mean. D22: no default flips (one of three Ladder clips gets worse).

## 5. SUPER LP24 4.4 (item 5)

Derived factor: the stage has no per-type factor, the panel grid is the display at unit 1.0, so the total over the display is 1.0. The default multiplies the row factor 0.45 by the type factor 4.4 = 1.98, about 2x. Horizon (A:16, SUPER wave 0 x 2 LP24 + MULTI LP12) at `--synth-super-lp24 <f>` (gap score):

| Variant | gap | 3..8 kHz band delta (dB, emu - hw) |
|---|---|---|
| default (4.4) | 2.31 | +5.5 |
| `--synth-super-lp24 2.2547` (total 1.015) | **0.99** | +1.3 |
| `--synth-super-lp24 2.0` | 1.12 | +1.2 |
| `--synth-super-lp24 1.0` | 1.84 | +1.6 |
| `--synth-filter-law 1.0` (all factors replaced) | 3.22 | -6.7 |
| `--synth-fw-env-law` | 4.18 | +11.8 |
| `--synth-fw-env-law` + `--synth-super-lp24 2.2547` | 3.35 | +9.0 |

The derived total fits one clip well (consistent with D116's three-clip finding that 2.0 beats 4.4), but `--synth-filter-law 1.0` (every factor replaced) is worse than the default, so the row factors are still compensating something else on the other layers of A:16, and the envelope law overshoots at 3..8 kHz. This is one clip: the default stays (D22).

## 6. Which program each result explains

| Program | Explained by | Not explained |
|---|---|---|
| A:27 4 Osc Funk Bass (Ladder24) | Item 4: `--synth-ladder-law` is 7 dB darker at 1.5 to 8 kHz at wheel 0 and about equal at wheel 127; item 2 minor (LFO <= 1.5 semitone) | running LFO scale |
| A:16 Horizon Whl (SUPER LP24) | Item 5: the 4.4 is about 2x the derived total (gap 2.31 to 0.99 at 2.2547); the envelope law adds +4 to +7 dB at 3..8 kHz at wheel 0 | the row factors on the LP12 MULTI layer and the split / arp |
| A:36 Aeon Pad Whl | Items 1 and 3 only (unit 1.0, resonance position); it has no Ladder, no SUPER LP24 and no cutoff LFO; `--synth-fw-filter` moves it -5.5 dB below 120 Hz and -6.5 dB at 3..8 kHz at wheel 0 | the remaining difference is outside the filter facts |

## Implications

- The 0.8 Ladder24 factor is explained as a missing position law, not a stage property; `--synth-ladder-law` is the derived replacement and became the default on the owner's OK of 2026-12-01 after listening to A:27 (D276; `--no-synth-ladder-law` opts out).
- The unit is 1.000 at `2F` on the base rows; `--synth-fw-filter` keeps 1.015 because it was scored with it.
- The SUPER LP24 4.4 is about 2x the derived total; 2.2547 fits A:16 but one clip does not flip a default.
- The running LFO scale is the only item of the five that could not be measured.

## Follow-ups

1. Running LFO scale: needs core 1's LFO rate path live (a harness that runs the PNO core 1 LFO from the ARM rate word).
2. A second Ladder hold-out clip (phat3 gets worse under the law; the position of its `R` against knob may carry the filter envelope).
3. Replace the other row factors one stage family at a time with the derived unit and the envelope law, scoring all 12 clips after each.
