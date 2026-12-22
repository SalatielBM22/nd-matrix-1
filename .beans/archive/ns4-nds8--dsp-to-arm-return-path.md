---
# ns4-nds8
title: DSP to ARM return path
status: completed
type: task
priority: normal
created_at: 2026-11-17T17:23:01Z
updated_at: 2026-12-22T19:06:36Z
---

Context: ARM reads DSP memory by SPI; harness served a test pattern. Higher Goal: live ARM-DSP link return channel (D147). Acceptance Criteria: - [x] inventory - [x] opt-in return source + tests - [x] end to end runs. Out of Scope: SY live chip, defaults. Summary of Changes: tools/arm_dsp_return*.py, docs/research/dsp-to-arm-return.md

## Summary of Changes
Reconciled 2026-12-22 against origin/main: The DSP to ARM read inventory is in docs/research/dsp-to-arm-return.md (D147). The opt-in return source and its end to end runner are tools/arm_dsp_return.py and tools/arm_dsp_return_run.py, with tests in tools/tests/test_arm_dsp_return.py and test_arm_dsp_return_run.py.

Note: Criteria are inline '- [x]' on one line and a Summary of Changes line already exists; only the status needs changing.
