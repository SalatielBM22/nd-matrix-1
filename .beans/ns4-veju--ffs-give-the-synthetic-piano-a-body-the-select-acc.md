---
# ns4-veju
title: 'FFS: give the synthetic piano a body the select accepts, find the pairs and the held note'
status: todo
type: task
created_at: 2026-12-07T21:23:49Z
updated_at: 2026-12-07T21:23:49Z
---

**Context**
ffs-mount.md s4: select is reached and gate A opens, but load 0xC00C0444 is not called and no (page, position) pair reaches the SMP with the synthetic body.

**Higher Goal**
Firmware-driven piano load in the LLE (OQ49).

**Acceptance Criteria**
- [ ] Body structure the select accepts (piano-sound-load.md), or a local-only .npno oracle
- [ ] Pairs DM(0x9240A..) and first SMP output reported; gate behaviour after 906 ticks explained

**Out of Scope**
Default flips.

**Summary of Changes**
(fill on completion)
