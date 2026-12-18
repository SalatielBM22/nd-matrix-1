---
# ns4-lrd1
title: 'Ladder24 law: host-rate independent default (D328)'
status: completed
type: task
created_at: 2026-12-18T21:00:00Z
updated_at: 2026-12-18T21:00:00Z
parent: ns4-39rq
---

**Context** D327 proved the Ladder24 law cutoff depends on the host sample rate; the exact pole fails the D22 guard (`synth_leaky`). **Higher Goal** a render that does not depend on the host rate, and closing the Boxxx kick gap. **Acceptance Criteria** - [x] isolate why `synth_leaky` brightens (not a cutoff error, noise row a third, rest a filter envelope term; flags swept) - [x] guard: 17 clips default before and after equal to 0.01 - [x] rate-independent default behind no flag, `--legacy-synth-ladder-step` restores the old stepping - [x] tests, spec, D328, D327 status - [x] Boxxx remaining gap: layer law closed by D87, P row open with the hardware recording named - [ ] exact pole default (blocked by `synth_leaky`). **Out of Scope** PR 946 cutoff LFO law. **Summary of Changes** `COMPAT_POLE_SCALE`, `fw_ladder_host_rate`, `--legacy-synth-ladder-step`, `synth_validate.py --extra=`, docs/research/boxxx-ladder-rate-default.md and data JSON.
