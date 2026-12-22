### D450. Dyn Comp as on the LLE is an opt-in; the layer level law needs no change

- **Status:** accepted (renumber on merge; D450 was free on `origin/main` and every open PR on 2026-12-21).
- **Context:** the `smp` census (D395) reads native minus LLE +7.3 dB (piano) and -13.0 dB (sample) at unity-gain lane taps. [lle-layer-gain-slopes](../research/lle-layer-gain-slopes.md) isolated one layer per program and compared level and velocity slopes.
- **Decision:** (1) `PianoLayer::firmware_dyn_comp`, `ns4 render-patch --firmware-piano-dyn-comp`: Dyn Comp changes neither the strike amplitude nor the output. Default off, not part of `--firmware-all`. (2) No level or velocity law changes otherwise, and no absolute gain change.
- **Why:** layer level slopes are 1.000 native and LLE host; piano velocity slopes agree in the median at Dyn Comp 0 (0.001 dB per step, with unexplained per-program outliers) and diverge with Dyn Comp 1 and 2; changing only that field (two programs) moves native and not the LLE, while KB Touch moves both. The LLE is the oracle, but no ARM edit word for Dyn Comp is known (OQ73) and the manual lists the function, so absence on the LLE is not proof about the hardware: opt-in only.
- **Alternatives:** make it the default (rejected, D22 and the gap above); remove the native compressor (rejected); correct the +8 to +10 dB offset (rejected: slopes cannot see it and the LLE receiver scales are ASSUMED).
- **Impact:** default renders unchanged (`render_hash` identical to `main`). One CLI flag.
- **Decided by:** agent, within the task's opt-in rule.
