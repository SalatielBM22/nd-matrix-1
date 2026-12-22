# Native rotary cabinet colour (opt-in `--rotary-cabinet on`)

- **Checked:** 2026-12-22
- **Sources:** [lle-leslie-amp-compare](lle-leslie-amp-compare.md) (D356: the `fw_adv_tail_*` rows were measured on the local 402-tap FIR0 tail, not re-measured here), `crates/nord-tools/src/bin/leslie_amp_compare` (synthetic chord, reproducible), `crates/nord-core/src/organ/rotary_cabinet.rs`. No firmware bytes, tables or disassembly are committed (D20, D128).
- **Question:** the native Model 122 rotary is -8.1 / -9.8 dB dark in 2 to 8 kHz and +13.7 dB bright in 8 to 16 kHz against the oracle Leslie with FIR0 (D356). Can a small opt-in stage close the three band levels without touching the default render?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Result

| Item | Result | Tag |
|---|---|---|
| Stage | per channel: RBJ high shelf (600 Hz, +12 dB) then two cascaded RBJ low-pass sections (5 kHz, Q 0.55), after the native rotary mix. `OrganLayer::rotary_cabinet = Some(..)`; `None` is the default and leaves the output byte identical | EMPIRICAL |
| Fit | grid search (54 + 18 runs) over shelf corner / gain and low-pass corner / Q / pole count, error = squared dB distance of the five band levels (sub, low, mid, pres, bril) of the slow and fast rows to `fw_adv_tail_slow` / `_fast` | EMPIRICAL |
| Band levels, dB (default / opt-in / firmware 402-tap) slow | sub -36.9 / -36.9 / -37.7; low -24.7 / -23.6 / -26.0; mid -30.9 / -23.9 / -23.5; pres -42.1 / -33.3 / -34.0; bril -65.0 / -81.9 / -78.7 | EMPIRICAL (run) |
| Band levels, dB, fast | sub -38.0 / -38.0 / -40.0; low -25.5 / -24.4 / -25.3; mid -30.4 / -23.0 / -24.3; pres -41.0 / -32.7 / -31.2; bril -61.4 / -75.7 / -75.2 | EMPIRICAL (run) |
| RMS, peak | RMS -23.98 to -19.93 (fw -20.99), -24.07 to -20.14 (fw -20.88); **peak -12.18 to -4.12 dB (fw -7.44)**: the stage is 3 dB hotter in peak than the oracle, because only band levels were fitted, not phase | EMPIRICAL (run) |
| Scope | organ layers and the TO ROTARY bus (piano / synth sent to the rotary mirror the cabinet from `organ_a`) | VERIFIED (test `mirror_carries_the_cabinet_and_keeps_its_history`) |
| Not modelled | the 402-tap phase response, the stereo width (0.515 / 0.493 against 0.495 / 0.512 fw, default 0.340 / 0.326) is a side effect, drive under type 7, and hardware | not done |

Reproduce (default row and opt-in row; the firmware rows need the local tail `NS4_LESLIE_TAIL`, D306):

```bash
cargo build --release -p nord-tools --bin leslie_amp_compare
./target/release/leslie_amp_compare | grep nat_rot_.*_norm
NS4_CAB=on ./target/release/leslie_amp_compare | grep nat_rot_.*_norm
```

## 2. Limits

- One `ASSUMED` synthetic chord (`CHORD_INPUT_NORM`, 12 harmonics) and one oracle run; the fit follows the D356 numbers, so it inherits their input assumptions. A different note set or a real B3 stream can move the bands.
- It does not claim hardware equality; the Part A clip comparison was not run (no clip in the cloud session).

## 3. Implications

Opt-in only (D22, D136). The default render, `render_hash` and goldens do not move.

## 4. Follow-ups

- Re-fit on a real B3 note stream and the Old Forest / Chords n Solo clips.
- A convolution with the 402-tap response (`--leslie firmware` with `NS4_LESLIE_TAIL`, D306) stays the exact route; this stage is the cheap one without local firmware data.
