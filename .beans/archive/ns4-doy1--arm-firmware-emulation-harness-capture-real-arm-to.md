---
# ns4-doy1
title: 'ARM firmware emulation harness: capture real ARM to DSP messages'
status: completed
type: task
priority: normal
created_at: 2026-11-12T23:41:20Z
updated_at: 2026-12-22T19:06:36Z
---

## Context
PR #70 recovered the ARM->DSP message format and sender families but not the organ drawbar/vibrato/percussion/rotary messages; the UI-to-sender chain runs through virtual calls.

## Higher Goal
Capture real parameter messages from the firmware itself and replay them into the DSP images.

## Acceptance Criteria
- [x] tools/arm_emu.py: unicorn ARM926 harness with stubs and port-level message capture, unit tests with synthetic ARM snippets
- [x] tools/arm_capture.py: strip setter 0xC0017088 and controller-word senders captured to JSONL/CSV, JSONL -> sharc-org --msg-script converter
- [x] Replay into the ORG image shows DM state changes
- [x] docs/research/arm-fw-emulation.md with method, memory map, stubs, limits
- [x] Organ drawbar/vibrato/percussion/rotary bursts captured (needs the full boot, see doc s5)

## Out of Scope
RTOS scheduler, timers, edit framework boot.

## Summary of Changes
See docs/research/arm-fw-emulation.md.

Reconciled 2026-12-22 against origin/main: The unicorn harness and capture tool exist with tests (tools/arm_emu.py, tools/arm_capture.py, tools/tests/test_arm_emu.py, test_arm_capture.py) and replay into the ORG image (docs/research/arm-fw-emulation.md). The organ bursts that this bean could not capture were captured later with the full boot: drawbars, vibrato, percussion and model (arm-organ-messages.md s10, organ-weights.md, organ-percussion-path.md) and rotor speed words (fx-leslie.md).

Note: Delivered by later work, not by this bean; caller may want to confirm that rotor speed words count as the rotary burst.
