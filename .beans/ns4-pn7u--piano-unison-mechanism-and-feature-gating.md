---
# ns4-pn7u
title: 'Piano: Unison mechanism, Dyn Comp / String Res / Soft Release gating by piano type'
status: in-progress
type: task
priority: low
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-23T00:00:00Z
---

## Context
Manual p.25-26: Unison uses transposed voices from neighbouring keys (stereo); Dyn Comp needs v6 pianos; String Res is off for Sml and EP; Soft Release damps EP release and is off for Clav and Harpsichord. `piano.rs` applies fixed detune cents (3.5, 7.0, 11.5), a power-law Dyn Comp and one Soft Release scale to every piano with no version, size or type check. See [manual-v16x-crosscheck](../docs/research/manual-v16x-crosscheck.md) D3 to D5, OQ73.

## Higher Goal
A piano setting that the instrument disables is silent in the core too.

## Acceptance Criteria
- [ ] Gating by piano version, size and type, using the library metadata the loader already reads (size and type done, opt-in `--piano-type-gating`; version open)
- [ ] EP Soft Release damps the release; Clav and Harpsichord ignore it (the Clav part is done under `--piano-type-gating`; EP needs a time the manual does not give)
- [x] Unison mechanism decided from the firmware (OQ73) before any DSP change (opt-in `--piano-unison-fw`, [piano-unison](../docs/research/piano-unison.md))
- [ ] Tests fail without the change; default renders of compatible pianos unchanged

## Out of Scope
Pedal Noise hardware detection.

2026-12-23: merged, both opt-in: firmware Unison (#1118, `--piano-unison-fw`) and type gating (#1131, `--piano-type-gating`). Remaining: version gating for Dyn Comp (factory files all carry version word `0x464`, `piano/npno_level.rs`) and the EP Soft Release time. #1226 (merged): no ARM word carries Dyn Comp; OQ73 now waits for a hardware clip and the gating check.
