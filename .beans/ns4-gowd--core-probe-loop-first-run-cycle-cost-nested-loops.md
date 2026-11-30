---
# ns4-gowd
title: 'Core probe: loop first-run cycle cost, nested loops, other loop-condition flags'
status: todo
type: task
priority: normal
created_at: 2026-11-29T05:42:51Z
updated_at: 2026-11-29T05:42:51Z
parent: ns4-4f1r
---

**Context**: docs/research/sharc-loops.md lists as not measured: the first-run cycle cost of a loop, nested loops, and loop conditions on flags other than AZ/AN. Pattern: gen_*_probe.py, sim_run.py, dxe2fixture.py, *_measured.rs.

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [ ] generator, fixture, measured dump and test
- [ ] model matches or differences are characterised in docs/research/sharc-loops.md

**Out of Scope**: fixing the jump-first/last loop-body mismatch (bean ns4-cafu, deferred, no firmware use)

**Summary of Changes**: (fill in on completion)
