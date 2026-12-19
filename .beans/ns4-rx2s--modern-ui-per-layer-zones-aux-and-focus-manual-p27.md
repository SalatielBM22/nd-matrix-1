---
# ns4-rx2s
title: 'Modern UI: per-layer zones, aux and focus (manual p.27-28, p.39)'
status: completed
type: task
created_at: 2026-12-19T02:33:46Z
updated_at: 2026-12-19T02:33:46Z
---

**Context** Modern UI zone strip always edited layer A, allowed zone sets the firmware cannot store and lit LEDs without a split.\n\n**Higher Goal** Fidelity to the Stage 4 manual.\n\n**Acceptance Criteria**\n- [x] Zones, Aux and focus per layer\n- [x] Only storable zone sets, dark LEDs without split\n- [x] Unit tests\n\n**Out of Scope** Mirroring program load into the Modern UI zones.\n\n**Summary of Changes** New modern_ui/zones.rs, strips send the focused layer, spec 9b.2.
