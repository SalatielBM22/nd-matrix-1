# Synth layer gain: native already squares the fader; the 16.4 dB FX1 gain has no native counterpart because native renders at host scale

- **Checked:** 2026-12-21
- **Sources:** code read in `crates/nord-core` (`engine/mix.rs`, `piano/downstream.rs`, `synth/render.rs`, `render_opts.rs`); committed notes [synth-layer-level-law](synth-layer-level-law.md) (D87), [host-scale-taps](host-scale-taps.md), [core-vs-lle-audio](core-vs-lle-audio.md), [piano-receiver-scale](piano-receiver-scale.md), and `docs/research/lle-synth-layer-gain-path.md` of PR #982 (read from branch `claude/lle-synth-layer-gain-pan-fx-c0b004`, not yet on main). No firmware, no `.reference/`, no factory bank, no `synth_validate` run in this session.
- **Question:** The LLE applies FX1 with `(v/127)^2` and a unity gain of 0.1513 (-16.4 dB). The native core already squares the fader. Where does the remaining 16.4 dB sit in the native path, and is a constant missing?

Tags per `.agents/rules/provenance-in-code.md`.

## 1. Answer

| # | Finding | Tag |
|---|---|---|
| 1 | The native synth fader is `(v/127)^2` by default (`Stage4Engine::synth_layer_law`, `engine/mix.rs` calls `piano::downstream::layer_gain(level, synth_layer_law)`). Ratios for v = 67 and 25 are 0.27831 and 0.03875, equal to the LLE FX1 ratios 0.27832 and 0.03876 within 2e-5. Tests: `piano::downstream::tests::layer_gain_matches_the_lle_fx1_ratios`. | VERIFIED (unit test, max err 1e-5 against the law; LLE ratios from PR #982 s1) |
| 2 | Native has no synth layer pan: `mix_outputs` scales L and R by the same gain; the only `pan` fields are the `.ns4y` preset writer and arp step pan. Test: `engine::mix::tests::synth_layer_level_has_no_pan` (L/R energy ratio equal at v = 67 and 25 within 0.1 %). | VERIFIED (unit test) |
| 3 | The 0.1513 FX1 gain has **no native equivalent and needs none**. The LLE lane (voice record, PNO core 2) is in DSP units; FX1 maps it to host scale. The native synth voice is built directly on the host scale: oscillator constant `VOICE_OSC_SCALE = 0.25` (`synth/render.rs`, VERIFIED at the filter input, within 0.1 dB), then the strip, the layer fader and the FX rack. There is no lane stage between voice and fader to carry a -16.4 dB. | VERIFIED (code read) for the structure; the absolute native level against the hardware is not shown here |
| 4 | The +16.7 dB census median (PNO core 2 voice window against the native held peak, 159 programs) is the LLE lane level, not a native error. The same table gives SD 10.2 dB, correlation 0.2, "not host scale" ([host-scale-taps](host-scale-taps.md) s1). The 0.3 dB agreement with the FX1 gain of 0.1513 is one coincidence of two medians, with a spread 30 times larger than the claimed match. | EMPIRICAL (n = 159, one run each); do not use as a calibration |
| 5 | Native already knows the FX core master word: `FX_MASTER_GAIN_WORD` = 0.1862 (PNO) / 0.1869 (SMP) in `piano/downstream.rs` (VERIFIED, `tools/fx_input_path.py`, [piano-receiver-scale](piano-receiver-scale.md)), 1.7 to 1.8 dB above the 0.1513 of the LLE run (0.1513 / 0.1866 = 0.811, the master fade-in and the ASSUMED volume 127, [core-vs-lle-audio](core-vs-lle-audio.md) s1). It is wired only into the `receiver_path_sample_scale` helper, not into any engine default. | VERIFIED (constant), ASSUMED (the fade-in explanation) |

## 2. Decision on a new option

No opt-in constant is added. A flat -16.4 dB in the native path would double count: the native voice is already calibrated at host scale (finding 3), and the census link that suggests a gap is weak (finding 4). The evidence would change if a hardware or oracle comparison showed the native synth level off by a constant; that is what the 17-clip `synth_validate` guard (D22 / D136) measures.

## 3. Not run (needs local data)

- The 17-clip `synth_validate` guard: not run, no clips. No render changed, so it should be bit-identical; the only code touched is two new tests.
- A native synth level against the hardware at a known layer level (Boxxx layer A, [lle-synth-layer-gain-path](lle-synth-voice-path.md) caveats): needs layers B, C, the arp and the piano in the LLE run.

## Implications

- Do not add a layer gain, pan or -16.4 dB stand-in to the native core. Promoting anything to a default needs the D22 / D136 guard and the owner's approval.
- Close the loop on level with a hardware recording of one synth layer at a known fader, not with the lane census.

## Follow-ups

- When PR #982 is on main, link its note from [synth-layer-level-law](synth-layer-level-law.md) and fold finding 1 into D343.
- Hardware level check of one synth layer at v = 67 and v = 25 (ratio 0.2783 / 0.0388, -11.1 dB / -28.2 dB re v = 127).
