---
# ns4-3o4j
title: 'FX defaults from the ARM Edt table: Vox clip gets +1.13 worse'
status: todo
type: task
priority: low
created_at: 2026-12-18T22:05:15Z
updated_at: 2026-12-18T22:05:31Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit row 4: --fx-defaults-firmware moves 341 programs, 55 over the criterion, words VERIFIED (D101), no init-patch clip (OQ34); Vox score +1.13.

**Higher Goal**: decide the FX defaults flip with evidence. Note: the sweep loads each program first, so the flag resets its saved FX settings to all eight table values; the 55 programs and the Vox regression measure that preset reset. Seven of the eight constructor defaults are already adopted; the remaining difference is the reverb_mix default.

**Acceptance Criteria**
- [ ] Measure the preset-reset effect and the remaining reverb_mix default difference separately
- [ ] Init-patch hardware clip or a LLE comparison for the 8 chain defaults
- [ ] Why Vox A:84 worsens explained (which of the 8 defaults)
- [ ] Owner decision recorded

**Out of Scope**: reverb ports.
