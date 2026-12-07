---
# ns4-eobo
title: 'FFS: decode the piano library directory walk (0xC00BA25C..0xC00BA448)'
status: completed
type: task
priority: normal
created_at: 2026-12-07T21:13:15Z
updated_at: 2026-12-07T21:23:48Z
---


**Context**
PR 874 mounts synthetic SMP files and the firmware looks them up, but the piano list stays empty and load/select are never called (docs/research/ffs-mount.md s3).

**Higher Goal**
Library list, select trigger and (page, position) pairs through the firmware's own path (OQ49, OQ22).

**Acceptance Criteria**
- [x] Walk decoded: name must end in .npno, list add 0xC00B92E4/0xC00B90F8 (ffs-mount.md s4)
- [x] Synthetic header makes the piano list non-empty, test + research doc (ffs_library_list.rs)
- [x] PIANO SELECT +3 detents reaches 0xC00AAA58 and DM(0x9403E)=1.0; pairs and first SMP output NOT reached (synthetic body) -> follow-up

**Out of Scope**
Default flips.

**Summary of Changes**
Walk decoded; synthetic `.npno` named file gives a list entry; +3 PIANO SELECT detents call the firmware select and open SMP gate A. Pairs/held note open.
