---
# ns4-xic0
title: 'LLE FX stage install: find the ARM event that starts the pump so every host carries the program FX'
status: todo
type: task
priority: high
created_at: 2026-12-20T13:35:07Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-tg1t
---

**Context**: Census rows organ_vox plain (host silent) and every organ row: the ARM writes no FX stage record on its own (lle-fx-stage-install: 0 of 2,765 posts to core 2, 1 of 3,506 to core 1), so the host is the lane times a flat 0.151 and Vox is digital silence at the host while its lane peaks at 0.0778. With the opt-in route (NS4_LLE_FX_INSTALL=1000,25, NS4_LLE_CORE_ALIAS=pno1:pno2, NS4_LLE_STRIP_TX=pno2:c0000:fx1:2, NS4_LLE_FIR_ACCEL=1) every organ host is audible and 8 to 16 dB closer to the native render. The program's amp, Mod 1/2, delay, compressor, EQ and reverb are therefore absent from every LLE host number.

**Higher Goal**: The LLE host buffer carries the program's FX chain without stand-ins, so FX slot parity can be measured through the engine and not only against the standalone oracle.

**Acceptance Criteria**
- [ ] Find the ARM event that starts the install pump 0xC021EEA0 on the real unit (recall, program change and key do not start it) and send it in the harness, or record why the harness cannot.
- [ ] organ_vox plain host_audible true without NS4_LLE_FX_INSTALL.
- [ ] Re-run the census; plain and route rows agree within 1 dB on the lane.

**Out of Scope**: FX Core 2 input (ns4-b1e0), reverb line lengths.

**Summary of Changes**: (fill when completed)

## 2026-12-23
Related evidence, no box ticked: `NS4_LLE_BOOT_POOLS=1` (D312, D349) lets the firmware pump install the PNO core 1 chain without `NS4_LLE_FX_INSTALL`; under opt-in `--fx-routing firmware` (D482) Vintage Vox J3 is audible at the host with no `NS4_LLE_FX_INSTALL` in the documented command (peak 0.0106, [lle-fx-routing](../docs/research/lle-fx-routing.md) s3, s4). The default route is still silent, the FX-core install start is not found, and the census was not re-run.
