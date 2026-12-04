---
# ns4-zjtq
title: SHARC+ cores use the ADSP-2157x interrupt vector numbering
status: in-progress
type: task
created_at: 2026-12-04T16:46:14Z
updated_at: 2026-12-04T16:46:14Z
---

**Context** The model used the 214xx vector table on every core; the 21571 latches SOVFI in IRPTL bit 7.
**Higher Goal** Faithful SHARC+ interrupt model for the FX/PNO/ORG cores.
**Acceptance Criteria**
- [x] Per-core VectorMap selected by sharc_plus; 214xx unchanged
- [x] SOVFI = IRPTL bit 7 on SHARC+, tests failing first
- [x] LLE golden digests equal before/after (4 scenarios)
- [x] check_cces_vectors.py covers the 2157x table
- [ ] LLE cores flagged SHARC+ (separate change)
- [x] simulator probes of CB7I/timer/arith vectors (`vec` mode, `corefacts_vec_measured.rs`)
**Out of Scope** LLE sharc_plus switch, ISR job renumbering.
**Summary of Changes** vectors.rs VectorMap/Event, interrupts.rs, stacks, timer, dag_modes, sysregs, tools/check_cces_vectors.py, docs.
