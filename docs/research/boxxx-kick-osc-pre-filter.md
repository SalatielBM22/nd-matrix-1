# Boxxx kick: the 0.25 oscillator constant belongs ahead of the Ladder24 filter

- **Checked:** 2026-12-20
- **Sources:** `crates/nord-core/src/synth/render.rs` (`VOICE_OSC_SCALE`), `fw_ladder.rs` (bit-exact loop), [boxxx-ladder-rate-default.md](boxxx-ladder-rate-default.md) s8 (ORG oracle: oscillator tap peak 0.25) and s11, [boxxx-oracle-corrections.md](boxxx-oracle-corrections.md), [boxxx-synth-level-decomposition.md](boxxx-synth-level-decomposition.md), hardware clips z0UQuhlwkWI (365 s, 30 s) and `_zksT69H30c` (730 to 802 s); numbers in [boxxx_kick_osc_pre_filter.json](data/boxxx_kick_osc_pre_filter.json). Issue 940.
- **Question:** why is the A:28 Boxxx kick missing in the native render, and which change brings it within 3 dB of the hardware kick-over-total?

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | The hardware kick is deterministic (coherent average equals incoherent average, the noise LFSR restarts per note): a 59 to 41 Hz ring of the saturating Ladder24 loop, 10 ms RMS profile -35 -17 -9 -13 -16 -14 -17 -22 -28 -30 dB, peak near 20 ms, gone by 80 ms | EMPIRICAL |
| 2 | Cause: the native applies `amp_env * velocity * gain * 0.25 * type_gain` after the filter. The 0.25 oscillator-stage constant (`P[16]`) is at the filter input in the oracle (oscillator tap peak 0.25). A linear filter cannot tell; the saturating ring level does not depend on its input, so the post-filter 0.25 costs about 12 dB (7.8 dB in the layer-level unit test) | VERIFIED placement, EMPIRICAL size |
| 3 | `--synth-osc-pre-filter` moves only the constant ahead of the filter. With `--synth-ladder-rate` the solo layer A fold peak goes -48.0 to -19.4 dB (hardware -10.9 raw, about -18.5 with the 7.6 dB video offset of `ref-video-z0uqu.md` s10). Either flag alone does not (-42.5 and -31.5) | EMPIRICAL |
| 4 | Full mix z0UQu, kick over total: default +2.2, rate +2.7, rate+pre +7.1, hardware +5.2 dB: within 2 dB. The 4K clip: native fold peak -19.7 against hardware -19.8 dB (its native piano is unusable, so kick over total is ill posed there) | EMPIRICAL |
| 5 | D22: fails. 17 clips mean 3.407 to 3.490 (lower is better); `sci_fi_80s` 1.35 to 1.86, `leaky_stabs` 0.69 to 1.53 (the `--synth-ladder-rate` cost of D336), `sweep_12db` 1.50 to 1.72. Stays opt-in | EMPIRICAL |
| 6 | 384 programs, rate+pre against default: 66 move by more than 0.01 dB RMS (19 by more than 1 dB; largest: E/J3 Soul Lead +8.0, D/Dramatic Opening +5.3, D/Mirror Image Pad +5.1, F/ZigZag Arp J3 +4.1, F/Glass Pad +3.4, F/Fresh Air Keys +2.9, C/Gray Pad Whl +2.9, F/ScissorSplit Whl +2.7), no NaN or Inf, the same 26 render-modes reach 0 dBFS before and after | EMPIRICAL |

## 2. Rejected hypotheses

Row3 gain compensation `DM(16) = 1 + row3*q` is about 1 (row3 about -0.003). Velocity has no native effect on this program. A longer filter envelope decay: 68 ms is the maximum within 5 dB. The oracle noise row and `--synth-fw-adr-law`: the ring is saturation limited. A loop defect: the stage is bit exact (1840 of 1840 oracle words). Moving amp envelope, velocity and gain ahead of the filter too: coherent -12.4 dB but a slower decay than the hardware; only the constant is VERIFIED, so only it moves.

## 3. Rate independence

The constant has no rate term. Unit test `the_constant_has_no_rate_term_so_the_ring_level_holds_at_44_1_48_and_96_khz`: ring peak within 3 dB at 44.1, 48 and 96 kHz with `--synth-ladder-rate`. The CLI renders at 48 kHz only.

## Implications

The kick needs both `--synth-ladder-rate` (exact pole, D336) and `--synth-osc-pre-filter` (D340). Together they fail D22 on `sci_fi_80s`, `leaky_stabs` and `sweep_12db`, so neither flips the default.

## Follow-ups

- The oracle (arp off, key 60) gives a layer A filter-out peak 0.03; a Python simulation of the full 74-semitone sweep gives about 0.17. Not reconciled.
- The 7.6 dB video offset is an estimate from piano and B3 clips.
- The native replay lacks KB HOLD, so the arp kicks only while keys are down; left-hand notes were held for the metric.
- `sci_fi_80s` and `leaky_stabs` need their own explanation before a default flip (a Ladder24 fit that assumes the post-filter constant).
