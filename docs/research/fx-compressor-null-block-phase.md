# Compressor null against the firmware model: the -48 dB was block phase, not a regression

- **Checked:** 2026-12-20 (`main` @ `046be2065`, release build `cargo +1.100.0`)
- **Sources:** `crates/nord-tools/src/fx_parity.rs`, `fx_parity_null` (`crates/nord-tools/src/bin/fx_parity_null.rs`), `crates/nord-core/src/fx/fw_compressor.rs`, commit `3cf5a98d5` (D187), [lle-parity-census](lle-parity-census.md) s4 (PR 975, bean ns4-aj6l), [fx-compressor-row](fx-compressor-row.md), [program-ranking-fx](program-ranking-fx.md) s3.3. No firmware bytes.
- **Question:** the census read the compressor null of the default chain against the firmware model at -47.7 to -48.8 dB (amounts 64 and 127) where the 2026-11-18 note read -85.6 to -89.7 dB. Did the native compressor or the LLE path regress, or is it the measure?

## 1. Answer

It is the measure. Neither the native compressor nor the LLE is involved: `fx_parity_null` compares two native chains (`FirmwareFx::PARITY` against the single-port model), and the native compressor is **bit-exact** against itself once the two chains see the same block phase.

| Step | Result | Tag |
|---|---|---|
| Reproduce `fx_parity_null` (noise, 65,536 frames) | comp amt 32 -326.0, amt 64 -48.8, amt 127 -47.7, amt 64 fast -48.8 dB | VERIFIED (command below) |
| Where it changed | commit `3cf5a98d5` (D187, 2026-11-21): `compressor_row` default on. Same harness with `compressor_row` off in both chains: amt 64 **-88.5 dB** (the old number); on: -48.8 dB | VERIFIED (scratch probe, same inputs) |
| Why | `fw_compressor` takes one peak per block of 4 frames and steps the gain per block. The PARITY chain has 2 frames of stage latency ahead of the compressor (first nonzero impulse frame 6 against 4 for the model), so its blocks group the noise differently from the model's. A shift of 2 is not a multiple of 4, so the output shift of `aligned_null_db` cannot line the blocks up. The D187 words (slope 0.75, log gain 6) amplify the regrouping; the ASSUMED words hid it at -88 dB | VERIFIED |
| Steady state, not a start-up transient | -49 dB in every window from frame 64 to 60,000 (row on); -116 dB with the row off | VERIFIED |
| Proof | the model fed the noise delayed by 2 frames (same block phase) nulls at **-329.3 dB** (row on) and -329.2 dB (row off); delays 0, 1 and 3 give -48.8, -50.3, -50.5 dB | VERIFIED |

## 2. Fix

`fx_parity::nulls` renders the compressor model on the input delayed by 0 to 3 frames and takes the best aligned null ([D342](../decisions/D342-the-compressor-parity-null-aligns-the-model-input-to-the.md)). The test `parity_nulls_against_the_firmware_model_and_the_engine_does_not` now asserts -120 dB for the compressor like every other family (it read -48.1 dB before the change and the limit was -40). Mod 1, Mod 2, EQ and delay are shift invariant and are unchanged. The default render, `render_hash` and the golden hashes do not change: only the test harness moved.

Result of `fx_parity_null` after the fix: compressor 4 cases, parity null -329.3 to -320.1 dB (was -326.0 to -47.7), engine null unchanged at -12.4 to -4.1 dB. `cargo test -p nord-tools --all-targets --all-features` passes.

## Implications

- The census row "compressor -48 dB, regression, cause unknown" is a harness artefact; bean ns4-aj6l closes with this note.
- The same block phase applies to any comparison of a layer chain with the block-rate compressor on against a model with a different upstream latency, for example `fx_defaults_cmp` (`aligned_null_db` only).

## Follow-ups

1. `fx_defaults_cmp` does not use `nulls`; it reads `aligned_null_db` directly and would show the same artefact for a compressor case with unequal upstream latency (none measured here).
