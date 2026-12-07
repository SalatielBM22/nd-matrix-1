---
# ns4-7ssr
title: 'FFS: check SMP mailbox addresses and staged halfword order on v1.68 and a real read'
status: todo
type: task
created_at: 2026-12-07T21:13:15Z
updated_at: 2026-12-07T21:13:15Z
---

**Context**
flash_service.rs SMP addresses (0xB637B/C, 0x96000, 0x9409F) come from the v1.66 SMP image; staged halfword order is ASSUMED equal to the SY's.

**Higher Goal**
OS-version agnostic FFS (audit of PR 870).

**Acceptance Criteria**
- [ ] Same listing check on the 1.68 SMP image; signatures still unique
- [ ] Halfword order confirmed against a real piano read or marked ASSUMED with reason

**Out of Scope**
New models.

**Summary of Changes**
(fill on completion)
