---
# ns4-vb5h
title: 'Reverb: line lengths in the LLE, native reverb against the firmware reverb'
status: todo
type: task
priority: normal
created_at: 2026-12-20T13:35:09Z
updated_at: 2026-12-20T13:35:09Z
parent: ns4-tg1t
---

**Context**: fx_parity_null: reverb is the only FX family without a default firmware port (FirmwareFx::PARITY has reverb and reverb_mix off): 24 cases, engine null -20.8 to +17.0 dB, a null worse than silence at amount 127 for every type. The LLE does install the multi-tap reverb routines (lle-program-reverb) but the ARM sets no line lengths [obj+0x34], [obj+0x38] (D323), so the tail is silent and no engine-versus-firmware reverb comparison exists. --firmware-reverb moves 348 of 384 programs, rarely above 3 dB.

**Higher Goal**: The native reverb is compared with the firmware reverb run by the LLE (tail, level, mix, GLOBAL on) and the gap is either closed or recorded.

**Acceptance Criteria**
- [ ] Find the writer of the reverb record fields +0x34 and +0x38 (D323 candidates) and deliver it in the harness; the LLE host has a reverb tail in the note.
- [ ] native reverb tail level and decay time against the LLE for 3 types, numbers in the census.
- [ ] Decision input for --firmware-reverb recorded (no default flip).

**Out of Scope**: Hardware reverb clips (OQ34 owner), FX Core 2.

**Summary of Changes**: (fill when completed)
