---
# ns4-7l7r
title: 'Host-rate dependence: 24 programs change over 3 dB or 500 Hz at 96 kHz'
status: todo
type: task
priority: high
created_at: 2026-12-18T22:05:12Z
updated_at: 2026-12-18T22:05:29Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s5: at 96 kHz 24 programs (145 over 1 dB or 250 Hz) differ from the 48 kHz render (J3 Soul Lead +10.7 dB, Dramatic Opening +9.2 dB, Classic Wah Clav -7.4 dB); 5 at 44.1 kHz. 13 clear with --legacy-fx-ports, 8 more with --legacy-all, 3 stay. OQ58.

**Higher Goal**: output independent of the host rate (the hardware has one rate); no hardware clip needed.

**Acceptance Criteria**
- [ ] Per-program bisect (default flag, FX port) for the 24 programs, table in docs/research
- [ ] Stages whose recurrence follows the host rate fixed (EQ at engine rate, Mod 1, delay, compressor as found)
- [ ] fw_parity_sweep --rates 44100,96000 shows no program over 3 dB or 500 Hz
- [ ] Re-run after PR 944 (Ladder24 host-rate defect) merges

**Out of Scope**: changing a default for tone reasons (D22).
