---
# ns4-7ui0
title: First core versus LLE audio comparison (B3 Old Forest)
status: completed
type: task
priority: normal
created_at: 2026-12-04T17:28:13Z
updated_at: 2026-12-04T17:33:49Z
---


**Context** The LLE golden streams pno-key and fx-chain are audible since PR 797; nothing compared them with the native core.

**Higher Goal** Measured evidence that the fast core sounds like the firmware path.

**Acceptance Criteria**
- [x] lle_golden --wav writes the host buffer
- [x] tools/compare_core_lle.py with unit tests
- [x] docs/research/core-vs-lle-audio.md with commands and results

**Out of Scope** Fixing the differences, flipping defaults (D22, D136), SY/SMP.

## Summary of Changes

- `lle_golden --wav DIR` (`crates/nord-lle/src/golden/wav.rs`, `cli.rs`, `run.rs`): host buffer of each run as float stereo WAV.
- `tools/compare_core_lle.py` + `tools/tests/test_compare_core_lle.py`: alignment, level, bands, shape, harmonics, envelope, release, null test.
- `docs/research/core-vs-lle-audio.md`: first measured comparison (B3 Old Forest, `pno-key` and `fx-chain`): LLE is 24 dB quieter, has no release tail (FX2 silent) and almost no energy above 2 kHz; same five partial frequencies, different amplitudes.
