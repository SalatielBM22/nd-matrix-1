---
# ns4-7d2q
title: Host-scale taps per engine (SY unsaturated, PNO2 post gain, SMP program level, layer B)
status: in-progress
type: task
created_at: 2026-12-07T19:34:32Z
updated_at: 2026-12-07T19:34:32Z
---

**Context**
Chain tap census rerun (PR 871, docs/research/chain-tap-census.md, audio-remaining row 24).

**Higher Goal**
Close the census gap causes.

**Acceptance Criteria**
- [ ] Causes 1, 3, 6, 7, 10. SY ring reads -19.3 dBFS on 64 of 83 programs; PNO2 window corr 0.08 with native. Brief: docs/research/chain-tap-census-followups.md
- [ ] Cause per program, opt-in fix or research note, census rerun

**Out of Scope**
Default flips without the owner's OK.

**Summary of Changes**
First result (docs/research/host-scale-taps.md): the layer level (firmware (v/127)^2 x key zone gain) applied to the PNO core 2, SMP and SY taps does not make any of them host scale (SD 4 to 11 dB, corr 0.0 to 0.5); `tools/census_level_law.py` repeats the test. No new harness tap yet: SY (not saturated: the voice is stalled, step word 0, blocked on the pitch entry, OQ22), FX post-gain bus behind PNO core 2 and the SMP bus tap per layer are the next steps (one session each).

Second result: opt-in `program_rank_chain.py --bus-layers` (SMP layer bus tap, `tools/smp_bus_levels.py`), pilot on 12 programs in docs/research/host-scale-taps.md s2b: layer A bus RMS median gap -0.3 dB in DAC terms, SD 2.8 dB; layer B needs a two-layer bind (the harness binds one piano layer). Full 152-program run not done. NB: a `sharc-live` built before D235 has no `B` command and hangs the harness for 600 s; build from this branch.

Third result: `--piano-bind-b` probe (note s2c): both piano layers bind and both send law-ok descriptors, but both use directory index 28271, and the flash holds one image: layer B bus needs a distinct index per sound plus a multi-image SmpFlash in sharc-live.

Layer B bus: blocked on ns4-veju (FFS mount does not yet reach a firmware-driven piano load); rec11 28271 is the unmounted file system value, not a stub input.
