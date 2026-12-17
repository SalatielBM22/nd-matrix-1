---
# ns4-veju
title: 'FFS: give the synthetic piano a body the select accepts, find the pairs and the held note'
status: in-progress
type: task
created_at: 2026-12-07T21:23:49Z
updated_at: 2026-12-07T21:23:49Z
---

**Context**
ffs-mount.md s4: select is reached and gate A opens, but load 0xC00C0444 is not called and no (page, position) pair reaches the SMP with the synthetic body.

**Higher Goal**
Firmware-driven piano load in the LLE (OQ49).

**Acceptance Criteria**
- [x] Body is not the blocker (real npno head gives the same result); missing: the firmware trigger of the load op 0xC00C0444 (empty pool [core+0x14])
- [ ] Find the caller of the load op (confirm key / program recall / deferred job); whole 148 MB npno does not mount (cause open)
- [ ] Pairs DM(0x9240A..) and first SMP output reported; gate behaviour after 906 ticks explained

**Out of Scope**
Default flips.

**Summary of Changes**
2026-12-16 hunt (negative, ffs-mount.md s6): eliminated name match, note/program-change triggers and 292 adjacent slot 0 call sites. Next: a data read watch on the manager list `[lib+0xA8]`.

Second pass (ffs-mount.md s7): opt-in `SysBus::watch_reads`; managers are never read after boot; select entry = list index. Next: log event types delivered at 0xC00CCFB8/0xC00CCFD8 and diff against the observer handlers.
