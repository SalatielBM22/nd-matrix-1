---
# ns4-tckn
title: Firmware reverb: rate match, oracle comparison and the default flip (D410)
status: completed
type: task
created_at: 2026-12-21T01:42:13Z
updated_at: 2026-12-21T01:42:13Z
parent: ns4-lle1
---

## Context
Owner decision 2026-12-21: the native reverb follows the firmware. PR #1000 ([lle-reverb-compare](docs/research/lle-reverb-compare.md), not merged) measured the default FDN against the firmware routines: tail 3.4 / 8.0 s against a flat 1.2 s on Hall / Cathedral, first echo 2.4 to 4.8 times early, wet 15 dB loud at `kRvbAmt` 38, narrower stereo. `FwReverbMulti` / `FwReverb` (opt-in `--firmware-reverb`) already render the routines word for word.

## Higher Goal
Make the core match the firmware and hardware, with the LLE (ARM + SHARC) as the oracle (epic `ns4-lle1`).

## Acceptance Criteria
- [x] The reverb routine runs at the DSP frame rate (`F = 43,402.34 Hz`) behind a rate converter; `--legacy-fx-rate` turns it off.
- [x] Failing-first test: the chain with the firmware ports is within T60 10 %, first echo 5 %, wet 1 dB, width 0.08 of `FwReverbMulti` for all ten types; the engine FDN misses them (`reverb_default_check`).
- [x] Metrics and A/B WAVs per type (`reverb_default_ab`), [reverb-default-fw](docs/research/reverb-default-fw.md).
- [x] D22 / D136 guard of the default flip re-run on the merged head: 17-clip mean 3.481 to 3.514 (+0.033), `sine_pluck` +0.59, sweep clean; no worse than the owner-approved result.
- [x] Owner approval 2026-12-21 ("pode fazer flip"); default flipped: `DEFAULT = ALL`, `--legacy-reverb`, `reverb_mix` 38 / 127, golden re-baseline.
- [x] Spec, D410, OQ34, ROADMAP updated.

## Out of Scope
Hardware tail clip; a direct LLE impulse render; real-time cost work (TD-14); the plugin's `Reverb Mix` default; organ / piano / synth engine changes.

## Summary of Changes
`fx/mod.rs`, `fx/reverb.rs` (rate match of the reverb routines), `nord-tools` `reverb_default_check` and `reverb_default_ab`, tests, D410, [reverb-default-fw](docs/research/reverb-default-fw.md). The default render of every program with a reverb changes (D410 flip); `--legacy-reverb` restores the engine FDN.
