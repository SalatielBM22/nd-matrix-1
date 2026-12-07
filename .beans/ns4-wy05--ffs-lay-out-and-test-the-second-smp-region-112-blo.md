---
# ns4-wy05
title: 'FFS: lay out and test the second SMP region (112 blocks, volume 1)'
status: todo
type: task
created_at: 2026-12-07T21:13:16Z
updated_at: 2026-12-07T21:13:16Z
---

**Context**
The second SMP block table (flash base 0x3F200000, 112 blocks) and the volume 1 manager were not exercised (ffs-mount.md follow-up 3).

**Higher Goal**
Complete library volumes for the exact LLE.

**Acceptance Criteria**
- [ ] Region base and header geometry verified by test
- [ ] Synthetic file mounts on volume 1

**Out of Scope**
Library list decode.

**Summary of Changes**
(fill on completion)
