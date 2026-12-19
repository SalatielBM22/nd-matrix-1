---
# ns4-85lr
title: 'Synth P rows and filter gain: 78 and 67 programs move, no clip improves'
status: todo
type: task
priority: low
created_at: 2026-12-18T22:05:14Z
updated_at: 2026-12-18T22:05:30Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit rows 2 and 3: --synth-filter-gain (78 programs over, median 2.6 dB) and --synth-oracle (67) with Smooth Lead 0.00 and A:25 +0.40 / +0.12.

**Higher Goal**: know which synth P-row path matches the hardware.

**Acceptance Criteria**
- [ ] One hardware clip that separates the flags from the default, or the flags retired as research aids
- [ ] Table row updated in firmware-flag-audit.md

**Out of Scope**: filter law factors (D132).
