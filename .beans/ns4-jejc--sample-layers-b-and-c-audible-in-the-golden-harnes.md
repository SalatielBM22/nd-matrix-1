---
# ns4-jejc
title: Sample layers B and C audible in the golden harness, with each program's own sample
status: todo
type: task
priority: normal
created_at: 2026-12-20T13:35:07Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-tg1t
---

**Context**: Census rows sample_b and sample_bc (Glass Pad, Hangar Choir): the golden sy-key scenario starts the SY voice (337 SY messages) but the host stays silent, because the SY writes frame words 2..5 for layers B and C and the golden bus never reads NS4_LLE_SY_LAYERS (lle-sy-layers-measured: only LleEngine::new does). lle_engine_run --sample with the flag gives host peaks 0.0026 and 0.0052 (-21 and -32 dB re the native render), but only with one stand-in sample for every layer. 59 factory programs have a B or C sample (53 of them also on A) and the native render plays each program's own samples.

**Higher Goal**: SAMPLE programs on layers B and C are audible in the golden harness and compared with the native render using the program's own sample.

**Acceptance Criteria**
- [x] lle_golden honours NS4_LLE_SY_LAYERS (opt-in, default off) by calling enable_sy_layer_routes on its bus; test fails first (silent without, driven with) and the matrix still equal.
- [x] sample_b and sample_bc rows host_audible true under the flag (41 of 41 with a per-program boot log, `lle-sy-layers-census.csv`, ns4-syl1).
- [ ] Flash mount (ffs-mount) or a per-program bind so each layer uses the program's own .nsmp4; native minus LLE level recorded.
- [ ] Find the constant 0.000421 FX1 input that does not depend on program or layer (lle-sy-layers-measured follow-up 3).

**Out of Scope**: The LLE synth lane; default changes.

**Summary of Changes**: (fill when completed)

(2026-12-23: sample layers in progress in a parallel session; text not re-audited.)
