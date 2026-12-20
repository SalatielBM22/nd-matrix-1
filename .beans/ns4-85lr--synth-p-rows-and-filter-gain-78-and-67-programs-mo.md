---
# ns4-85lr
title: 'Synth P rows and filter gain: 78 and 67 programs move, no clip improves'
status: in-progress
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

## Status 2026-12-19 (open, blocked on local clips)

No code defect: 78 and 67 programs are a deliberate level change; both flags fail the D22 bar on the 16 committed clips. `tools/synth_flag_guard.py` reproduces it, and a fresh 351-program census (v1.66 bank) is in `docs/research/data/synth-p-rows-census.csv`. Missing: the 16-clip re-run on current main and two single-note recordings; commands in `docs/research/synth-p-rows-clip-separation.md` s4.
