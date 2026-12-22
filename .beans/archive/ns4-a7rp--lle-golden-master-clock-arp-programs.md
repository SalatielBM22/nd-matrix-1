---
# ns4-a7rp
title: 'LLE golden path: Master Clock return for the six silent arpeggiator programs'
status: completed
type: task
priority: normal
created_at: 2026-12-21T22:00:00Z
updated_at: 2026-12-21T23:00:00Z
parent: ns4-tg1t
---

**Context**: D390 (synth tap) left six arpeggiator programs silent in `lle_golden`.

**Higher Goal**: Every census program has an LLE number to compare the native core with.

**Acceptance Criteria**
- [x] The reason the six stay silent is shown with feed off / on runs and ARM call counts.
- [x] Opt-in, default off, plain output unchanged with a test.
- [x] Status, peak and RMS of the six in a derived data file.
- [x] Arp step compared with the native engine.

**Out of Scope**: The golden path tempo (OQ87), synth gain path (OQ70), any default.

**Summary of Changes**: `NS4_LLE_MASTER_CLOCK` (D445), `tools/lle_arp_census.py`, [lle-arp-census](../docs/research/lle-arp-census.md).
