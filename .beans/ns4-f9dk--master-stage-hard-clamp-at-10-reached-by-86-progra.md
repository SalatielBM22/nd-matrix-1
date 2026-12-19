---
# ns4-f9dk
title: 'Master stage: hard clamp at 1.0 reached by 86 programs under a dense chord'
status: in-progress
type: task
priority: normal
created_at: 2026-12-18T22:05:16Z
updated_at: 2026-12-18T22:05:32Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s6: no NaN/Inf/panic; the output clamps at exactly 1.0 (9 programs on a 4-note v100 chord, 86 on 11 notes v127, B3 Shade 9.6 percent of samples); hardware clips peak -2.9 to -11.6 dBFS. OQ59.

**Higher Goal**: a master stage that models the hardware output or a justified clamp.

**Acceptance Criteria**
- [x] FX image output stages decoded (hard clips), recorded in docs/research/master-stage-clamp.md
- [ ] PNO, ORG and SMP images searched for a limiter or soft-clip word (needs local data, command in s5 of the note)
- [x] Decision (D338): keep the hard clamp, add no limiter; the level staging stays with the organ and piano level beans

**Out of Scope**: default level flips without evidence.

## Summary of Changes

Docs only: `docs/research/master-stage-clamp.md`, D338, OQ59 narrowed, follow-up 7 of the flag and parity audits updated. No render changes (0 of 384 programs move). Finding: Sub outputs 3-4 and the output trim sit outside the clamp (`engine/mix.rs:157-159`), unreachable at default routing and 0 dB trim. Local work left: scan the PNO, ORG and SMP images, trace the DAC word for all four outputs.
