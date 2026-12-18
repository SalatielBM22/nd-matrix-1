---
# ns4-69p5
title: 'LLE program reverb: find the writer of the reverb line lengths'
status: in-progress
type: task
created_at: 2026-12-18T04:57:55Z
updated_at: 2026-12-18T04:57:55Z
---

**Context** D313/D323: the firmware installs the program reverb stages but the 12 reverb records keep +0x34/+0x38 = 0, so the stage is silent. **Higher Goal** Compare native reverb with the firmware stage. **Acceptance Criteria** - [x] ARM store/call capture opt-in (D323) - [x] records located, edit never writes the lengths - [ ] writer of +0x34/+0x38 found - [ ] tail/level compared with FirmwareFx::reverb - [ ] Amp To Rotary (needs factory bank program, D148) **Out of Scope** native changes, defaults, the 31-word boot pool gap. **Summary of Changes** arm_wwatch.rs, lle-program-reverb s5, D323.
