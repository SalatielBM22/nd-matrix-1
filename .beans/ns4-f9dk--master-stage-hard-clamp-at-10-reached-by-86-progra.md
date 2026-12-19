---
# ns4-f9dk
title: 'Master stage: hard clamp at 1.0 reached by 86 programs under a dense chord'
status: todo
type: task
priority: normal
created_at: 2026-12-18T22:05:16Z
updated_at: 2026-12-18T22:05:32Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s6: no NaN/Inf/panic; the output clamps at exactly 1.0 (9 programs on a 4-note v100 chord, 86 on 11 notes v127, B3 Shade 9.6 percent of samples); hardware clips peak -2.9 to -11.6 dBFS. OQ59.

**Higher Goal**: a master stage that models the hardware output or a justified clamp.

**Acceptance Criteria**
- [ ] ARM and FX images searched for a master limiter or soft-clip word, result in docs/research
- [ ] Decision: model it, or keep the clamp and lower the level staging (see organ and piano level beans)

**Out of Scope**: default level flips without evidence.
