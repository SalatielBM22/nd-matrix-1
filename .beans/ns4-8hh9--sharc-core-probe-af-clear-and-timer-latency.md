---
# ns4-8hh9
title: 'SHARC core probe: AF clear and timer latency'
status: completed
type: task
created_at: 2026-11-29T04:45:27Z
updated_at: 2026-11-29T04:45:27Z
---

**Context**: model assumed AF clear and timer latencies 2/1 (PRM). **Higher Goal**: promote ASSUMED core facts to VERIFIED on the CCES simulator before the trial ends. **Acceptance Criteria**
- [x] probe generator, fixture, measured dump committed
- [x] timer latencies fixed to the measured 1/2
- [x] unit tests updated
**Out of Scope**: interrupt entry latency (ENTRY_STALL).
## Summary of Changes
core_measured.rs, timer.rs constants, alu.rs tag, docs/research/sharc-core-probes.md.
