---
# ns4-by4f
title: 'OQ20: trace the 11.7 dB of native --piano-slew-fw against the LLE SMP lane'
status: completed
type: task
created_at: 2026-12-21T00:34:51Z
updated_at: 2026-12-21T00:34:51Z
---

## Context\nPR 992 measured native --piano-slew-fw 11.6-11.7 dB under the LLE SMP lane.\n\n## Higher Goal\nPiano level parity with the LLE.\n\n## Acceptance Criteria\n- [x] Cause attributed with a failing-first test\n- [x] Opt-in --piano-smp-ring, no default change\n- [x] Data, note, decision D356\n\n## Out of Scope\nThe 0.4-0.5 dB residual; the ring-to-host +5 dB.\n\n## Summary of Changes\nNew opt-in flag, research note, data JSON, D356.
