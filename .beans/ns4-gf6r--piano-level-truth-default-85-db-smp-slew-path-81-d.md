---
# ns4-gf6r
title: 'Piano level truth: default +8.5 dB, SMP slew path -8.1 dB on Velvet'
status: todo
type: task
priority: normal
created_at: 2026-12-18T22:05:13Z
updated_at: 2026-12-18T22:05:29Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s3.2: --piano-slew-fw moves 140 programs by a median -14.5 dB; the Velvet clip lies between default and slew (D72, OQ20).

**Higher Goal**: a piano level path with a verified receiver scale.

**Acceptance Criteria**
- [ ] LLE or firmware run that fixes the receiver scale between the SMP stream and the DAC
- [ ] A piano clip of known level (or both Part A and DSoundman reconciled)
- [ ] Decision recorded in DECISIONS.md, OQ20 answered or narrowed

**Out of Scope**: pedal and Touch laws (already default).
