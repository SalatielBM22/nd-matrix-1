---
# ns4-wv7t
title: Render option tests independent of NS4_WAVE_TABLES
status: completed
type: bug
priority: normal
created_at: 2026-12-22T05:00:00Z
updated_at: 2026-12-22T05:30:00Z
---

**Context**: Six `nord-core` lib tests failed when `NS4_WAVE_TABLES` was set: the variable turns `synth_wave_bank` on, and they compared against the defaults.

**Higher Goal**: The suite gives the same result with and without a local OS update file.

**Acceptance Criteria**
- [x] `cargo test --release -p nord-core --lib` passes with and without the variable (2679 passed both ways, OS v1.66).
- [x] No runtime change and no skipped tests.

**Out of Scope**: Other environment variables, the WAVE-bank default itself.

**Summary of Changes**: `FirmwareOptions::from_args_with_env` takes the variable's value; `from_args` reads it and calls that. The six tests pass `None`.
