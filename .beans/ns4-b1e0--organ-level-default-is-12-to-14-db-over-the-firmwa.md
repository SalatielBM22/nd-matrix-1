---
# ns4-b1e0
title: 'Organ level: default is 12 to 14 dB over the firmware lane, 3 dB under the B3 clip'
status: todo
type: task
priority: normal
created_at: 2026-12-18T22:05:13Z
updated_at: 2026-12-18T22:05:30Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s3.2 and organ-level-per-engine: --organ-level chain moves 23 of 44 organ programs by a median -6.8 dB; B3 clip RMS default -2.8, chain -13.4 dB; Farfisa ignores the level law.

**Higher Goal**: an organ bus level with a verified term between the lane and the clip.

**Acceptance Criteria**
- [ ] Trace the term between the PNO lane and the hardware output (FX core 2 input, OQ24)
- [ ] Farfisa bus path takes the organ level law or the reason is recorded
- [ ] Decision recorded; the B3 Leslie shape gain (-4.4 score) kept in view

**Out of Scope**: tone-source flips.
