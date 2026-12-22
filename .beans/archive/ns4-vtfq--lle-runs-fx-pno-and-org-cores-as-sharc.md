---
# ns4-vtfq
title: LLE runs FX, PNO and ORG cores as SHARC+
status: completed
type: task
priority: normal
created_at: 2026-12-04T18:53:16Z
updated_at: 2026-12-22T19:06:38Z
blocked_by:
    - ns4-nide
---

**Context** The LLE booted every chip as a plain core; FX/PNO/ORG run on an ADSP-2157x.
**Higher Goal** Faithful chip model in the LLE (2157x vectors, PC stack, registers).
**Acceptance Criteria**
- [x] PeriphOpts.sharc_plus, set by periph_for for fx1 fx2 pno org org1; sy and smp unchanged
- [x] lle_golden idle/pno-key/org-key/fx-chain keep the pins from main; --matrix equal
- [x] PNO core1/core2: identical steps, pc, cycles, DM hash with and without the flag
- [x] ORG and FX images checked (SRAM from `tools/ns4_dsp_ldr.py --sram`): identical with and without the flag
- [x] Speed measured with `lle_sharc_bench` (see the PR): the interpreter costs 0-7 % more as SHARC+; uop blocks still run on SHARC+ cores in the pass loop (the guard is only in run_jit/run_aot/run_uop), `uop-checked` equal on ORG core 2 and FX core 2
- [x] PNO core 1 and FX core 1 under `uop-checked` (need their start messages)
**Out of Scope** New golden scenarios with sound (golden audio is silent).
**Summary of Changes** runner/periph_run.rs, nord-lle load/mod.rs, tests/sharc_plus_chips.rs, docs.

## Summary of Changes
Reconciled 2026-12-22 against origin/main: PeriphOpts.sharc_plus runs the FX, PNO and ORG cores as SHARC+ (crates/nord-sharc/src/runner/periph_run.rs, tests/sharc_plus_chips.rs). lle_golden under uop-checked, including PNO core 1 and FX core 1, showed no difference from the interpreter (docs/research/sharc-plus-census.md).

Note: The same note says that run is silent and does not discriminate the SHARC+ rules; case files prove the rules.
