---
# ns4-eobo
title: 'FFS: decode the piano library directory walk (0xC00BA25C..0xC00BA448)'
status: in-progress
type: task
priority: normal
created_at: 2026-12-07T21:13:15Z
updated_at: 2026-12-07T21:13:26Z
---

**Context**
PR 874 mounts synthetic SMP files and the firmware looks them up, but the piano list stays empty and load/select are never called (docs/research/ffs-mount.md s3).

**Higher Goal**
Library list, select trigger and (page, position) pairs through the firmware's own path (OQ49, OQ22).

**Acceptance Criteria**
- [ ] Walk decoded: what header/name/type word it needs, what it adds to the list (0xC00B92E4)
- [ ] Synthetic header makes the piano list non-empty, test + research doc
- [ ] PIANO SELECT turn reaches 0xC00AAA58, report pairs and first SMP output

**Out of Scope**
Default flips.

**Summary of Changes**
(fill on completion)
