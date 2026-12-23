# Absolute level chain: the 16.4 dB between the LLE synth lane and the native render is consistent with the FX1 stage, which the native core does not have by design

- **Checked:** 2026-12-21
- **Sources:** code in `crates/nord-core` (`piano/downstream.rs`, `engine/mix.rs`, `fx/master.rs`, `synth/render.rs`, new `level_chain.rs`); committed data and notes [host-scale-taps](host-scale-taps.md) s1 (census, n = 159), [lle-synth-layer-gain-path](lle-synth-layer-gain-path.md) s1, [synth-layer-gain-native-vs-lle](synth-layer-gain-native-vs-lle.md), [lle-amp-stage](lle-amp-stage.md) addenda 6, 9 to 12, [piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md), [piano-slew-ring-gap](piano-slew-ring-gap.md) (D358), [organ-level-hardware-balance](organ-level-hardware-balance.md) (D334), [audio-remaining](audio-remaining.md) rows 3 and 25. **No firmware, `.reference/`, factory bank, LLE run or hardware clip was available in this session**: every LLE number below is quoted from those notes, not re-measured.
- **Question:** Where do the native core and the LLE diverge in absolute level between the voice and the host tap, which stage owns the ~16.4 dB synth layer gap (census median +16.7 dB, SD 10.2 dB, n = 159), and can a stage be corrected by an opt-in flag?

**Update 2026-12-21 ([fx1-stage-gains](fx1-stage-gains.md), D475):** the 0.811 of findings 1 and 3 is the FX1 per-bus words `0.25 x 3.25` (not a fade-in or start-up volume), and finding 5 is replaced: the piano takes `1.14 x 2.5`, not the synth gain. The constants of `level_chain.rs` below changed accordingly.

Tags per `.agents/rules/provenance-in-code.md`. No default, render or `render_hash` changed; no opt-in flag added (s4).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | The census gap is **consistent with a unit mismatch of the tap**, not a missing native gain. The LLE tap is the PNO core 2 voice record (before FX core 1). FX1 multiplies it by the layer fader `(v/127)^2`, the master word and a start-up factor (measured unity gain 0.1513, -16.4 dB), and the DAC doubles it. The native render is built at DAC-fraction scale from the voice on and has no lane stage. FX1 predicts a lane-over-native gap of +16.40 dB when the lane carries the same `level^2` fader as the native side. [host-scale-taps](host-scale-taps.md) s1 lists three PNO core 2 rows (n = 159): no law +16.7 dB (residual +0.3), x level +17.6 (+1.2), **x level^2 +14.2 (-2.2 dB, about 2 standard errors; the row has SD 11.3 dB so its SE of the median is 1.1 dB; the no-law row has SD 10.2 and SE 1.0 dB)**. The x level^2 row is the like-for-like one for the firmware law, so the residual is -2.2 dB, not +0.3 dB. Same note: "No tap became host scale", corr 0.2, SD 10.2 dB. | EMPIRICAL (n = 159, one run each; 0.1513 from one run); consistent with, not proven |
| 2 | The census cannot be used as a calibration: SD 10.2 dB is 5 to 30 times the 0.3 to 2.2 dB residuals and correlation with the native peak is 0.2. A constant -16.4 dB in the native path would be wrong for individual programs and double count the native voice scale. | EMPIRICAL |
| 3 | The gain at FX1 is the verified master word `0x3E3F1412` (0.1866) times 0.811, a factor with no firmware word (fade-in or start-up volume, [core-vs-lle-audio](core-vs-lle-audio.md) s1). The 0.811 is **1.8 dB** and is the only unproven stage between the lane and the host. | VERIFIED (0.1866), ASSUMED (0.811) |
| 4 | In the native default chain the only gain stages after the layer fader are the unity ones and the **default master compressor**: `program_gain`, `pedals.volume_gain()` and the output trim are 1.0 (test), and `MasterBus::default` has `compressor_amount` 0.25 with no firmware compressor, so below envelope 0.5 it applies gain `1 + 0.15 * 0.25 = 1.0375` (+0.32 dB) and above it level-dependent compression `1 / (1 + 0.25 (env - 0.5) 2)`, then a hard clip at 1.0 (the firmware clips at 0.999, D338). The tests pin the three unity words, not unity through the master bus. Neither compressor term has an LLE counterpart in the lane census. | VERIFIED (tests for the unity words; `fx/master.rs` code read for the compressor) |
| 5 | The native **piano** default (0.55 per `y / 8192`) is 0.83 dB under the SMP ring (2.0 per `y / 8192`, VERIFIED) pushed through the synth-layer FX1 gain and the DAC (`2.0 * 0.1513 * 2 = 0.605`). So the 11.2 dB of D358 is the ring unit before FX1, not a native deficit. Test: `level_chain::tests::native_piano_default_is_within_one_db_of_the_ring_through_fx1`. | VERIFIED (arithmetic), ASSUMED (piano takes the synth FX1 gain) |
| 6 | The synth voice scale (`VOICE_OSC_SCALE` 0.25) is VERIFIED only at the filter input; nothing in this session ties the native synth **host level** to hardware, so the absolute level of the native synth is not proven right, only not shown wrong by the census. | VERIFIED (filter input), open (host) |

## 2. Tap table (core against LLE)

Unit: peak or RMS as a fraction of DAC full scale. "n/a" = the native core has no such tap.

| Stage | LLE | Native | Gain | Source | Tag |
|---|---|---|---|---|---|
| Voice record (PNO core 2 lane, SY tap) | the tap of the census | n/a (voice built at host scale) | native `VOICE_OSC_SCALE` 0.25 at the filter input | `synth/render.rs`; [synth-osc-gain-oracle](synth-osc-gain-oracle.md) | VERIFIED (filter input) |
| Layer fader | FX1 rows 17..19, `(v/127)^2` | `layer_gain(level, synth_layer_law)` in `engine/mix.rs` | ratios 0.27831 / 0.03875 in both | D87, D343, [synth-layer-gain-native-vs-lle](synth-layer-gain-native-vs-lle.md) | VERIFIED |
| FX1 unity gain (post-fader, per layer) | 0.1513 (-16.4 dB) = master word 0.1866 x 0.811 | none | **-16.4 dB LLE only** | [lle-synth-layer-gain-path](lle-synth-layer-gain-path.md) s1 | VERIFIED (0.1866), EMPIRICAL (0.1513), ASSUMED (0.811) |
| Host x to DAC word | `fix(clip(2 x, 0.999))`, +6.02 dB | native unit is already the DAC fraction | +6.02 dB LLE host WAV to DAC | [lle-amp-stage](lle-amp-stage.md) add. 6 s19 | VERIFIED |
| Mono convention | host mono mix, held window 0.0875 to 0.2375 s | same window in `compare_core_lle.py` | 0 | [lle-amp-stage](lle-amp-stage.md) add. 9 | EMPIRICAL |
| Program gain, volume pedal, trim | n/a on the lane | 1.0, 1.0, 1.0 by default | 0 | `engine/tests_level_chain.rs` | VERIFIED (test) |
| Default master compressor (`MasterBus`, amount 0.25) | not in the lane tap | gain 1.0375 below envelope 0.5, compression above | +0.32 dB small signals | `fx/master.rs` `process_frame` | VERIFIED (code read) |
| Final clip | 0.999 (`0x3F7FBE77`) | 1.0 | 0.01 dB | D338, `fx/master.rs` | VERIFIED / ASSUMED (1.0) |

Net lane to DAC at layer level 1: `0.1513 * 2` = 0.3026 = **-10.38 dB** (`level_chain::lle_lane_to_dac_gain(1.0)`). The census reads the lane at `+6.02 dB` (DAC terms) before comparing, so its table carries 16.4 dB where the lane-to-DAC gain is 10.4 dB; only the +6.02 dB version is comparable (a raw lane census would leave a 6 dB residual).

## 3. The other two known gaps

**(b) Piano against organ under one common path, K = 2.8 (OQ24).** The firmware organ lane (PNO core 1) is the verified chain `1.6 x 1.3 x 0.3732 = 0.776` and equals the LLE host without `K` (D315: Vox +0.6 dB n = 4, B3 -3.5 dB n = 16); the census calls it the host-scale reference (+2.1 dB gap), so the organ lane does not obviously pass through the 0.1513 synth-layer FX1 gain. Whether organ and piano share one FX1 gain is a **hypothesis**: 0.1513 is one synth-layer run, and the piano item 5 is ASSUMED. If it holds, the native piano default sits where the SMP ring would land after FX1. The 25 dB spread between piano and organ clips is not explained by any stage tabulated here (current figure: [level-spread-budget](level-spread-budget.md)). D334 puts the native organ default at -3.3 dB (mean absolute 3.7) against ten clips and the organ-minus-piano balance at -8.2 / +2.1 dB in two videos, with the `chain` variant worse. A hardware clip of one organ and one piano note at a known fader is required. Status unchanged: `K` EMPIRICAL.

**(c) LLE host against the clips (B3 +3.6 dB, Vox -10.4 dB).** Quoted from [lle-amp-stage](lle-amp-stage.md) add. 10 to 12, same convention. Vox: 4.15 dB is the swell pedal (opt-in `NS4_LLE_CC`), 6.2 dB residual is shared by the native `chain` variant. Not re-measured; the residual is downstream of the lane (FX core 2 excluded, [vox-fxcore2-return](vox-fxcore2-return.md)) or in the recording. Nothing in the tap table separates B3 from Vox.

## 4. Why no opt-in flag

A flag would multiply the native path by 0.1513 (or 0.3026 with the DAC). The evidence says the native render is already on the DAC scale, so the flag would move the native synth 10.4 dB away from the scale its filter input is verified at, and the only support is a median of 159 programs with SD 10.2 dB. Per the task, an opt-in correction needs a proven stage; the stage consistent with the gap (FX1) is a LLE stage, so the "correction" belongs to the LLE comparison tools (apply `lle_lane_to_dac_gain` to the lane before comparing), not to the core. `tools/compare_core_lle.py` carries the DAC convention; no tool calls `lle_lane_to_dac_gain` yet. Default audio is unchanged, so the D22 / D136 guard (17-clip `synth_validate`, 384 programs) was not needed and **not run**; `render_hash` unchanged (no render code touched).

## 5. Reproduce

```text
CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 test -p nord-core --lib level_chain
# census: docs/research/data/lle-parity-census.json, host-scale-taps.md s1 (tools/census_tap_gap.py)
# FX1 run (local OS v1.66 image): lle-synth-layer-gain-path.md s6, tools/lle_layer_probe.py law
```

## Implications

- Compare lane taps to native renders only after the FX1 stage (`level_chain::lle_lane_to_dac_gain`, not yet used by any tool); the raw census median looks like a stage offset, not a native error.
- The native core has no missing gain between the voice and the host; its absolute level rests on the voice scales and the clip fits (K, VOX_BUS_GAIN), which are EMPIRICAL.
- The 0.811 start-up factor of FX1 (1.8 dB) is the one unproven link; settling it moves the LLE comparison by 1.8 dB, not the core.

## Follow-ups

- Local, OS v1.66: run `lle_engine_run --synth-tap` at layer levels 1.0 and 0.5276 on three programs to confirm 0.1513 is program independent (today one run); then trace the 0.811 factor (`DM(0xB6518)` level word during the first 6,000 ticks, `tools/arm_master_level.py`).
- Local (decides finding 1): a same-program census of FX1 out (host) against the native render with `NS4_LLE_SY_LAYERS=1`, to replace the lane census whose SD is 10.2 dB.
- Hardware: one synth layer at v = 127, 67 and 25 on a known program, plus one organ and one piano note at a known fader (OQ24, row 25).
