---
# ns4-hx3v
title: Golden harness replays the recorded ARM boot stream
status: completed
type: task
priority: normal
created_at: 2026-12-01T00:06:44Z
updated_at: 2026-12-22T19:06:37Z
---

**Context**: the golden world never delivered the ARM boot's DSP messages (290 for SY), so sy-key and smp-key could not be driven (PR 728 left them PENDING).

**Higher Goal**: a golden that can disagree about the SY and SMP chips before the SY FIFO bias flip (D274, PR 775).

**Acceptance Criteria**
- [x] FirmwareWorld reads DIR/boot_log.jsonl and wraps ARM0 in BootLogArm
- [x] the wrapper forwards the ARM tier calls
- [x] the file enters the images fingerprint
- [x] matrix rows equal on real images (idle, pno-key)
- [x] sy-key and smp-key enabled (next PR)

**Out of Scope**: enabling sy-key and smp-key, eeprom per scenario, uop SKIPPED rows for SY and SMP.

## Summary of Changes
Reconciled 2026-12-22 against origin/main: The golden world replays the recorded ARM boot log through BootLogArm. The sy-key and smp-key scenarios are no longer pending (crates/nord-lle/src/golden/scenario.rs). Their driven results are recorded in docs/research/golden-audio.md.
