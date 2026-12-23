---
# ns4-69p5
title: 'LLE program reverb: find the writer of the reverb line lengths'
status: in-progress
type: task
created_at: 2026-12-18T04:57:55Z
updated_at: 2026-12-23T04:00:00Z
---

**Context** D313/D323: the firmware installs the program reverb stages but the 12 reverb records keep +0x34/+0x38 = 0, so the stage is silent. **Higher Goal** Compare native reverb with the firmware stage. **Acceptance Criteria** - [x] ARM store/call capture opt-in (D323) - [x] records located, edit never writes the lengths - [x] writer of +0x34/+0x38 found (inline in FX unit ctor `0xC01155EC` at `0xC0117328`, reading `0xC44` / `0x5000 << 1` via `bl 0xC0011B60` at `0xC011738C` / `0xC0117770`, served under opt-in `NS4_LLE_BOOT_POOLS=1`, D349) - [x] tail/level compared with FirmwareFx::reverb ([reverb-lle-vs-port](../docs/research/reverb-lle-vs-port.md): the LLE tail is longer and louder; which of the two tap word sets is right stays open) - [ ] Amp To Rotary (needs factory bank program, D148) **Out of Scope** native changes, defaults, the 31-word boot pool gap. **Summary of Changes** `crates/nord-lle/src/boot_pools.rs` (`REVERB_LEN_READ_SITES`), `docs/research/lle-program-reverb.md` s6, `docs/specs/lle-engine.md`, `docs/ROADMAP.md`, D349. Before/after `pno-key@14000`: saturated `DM 0x94384` replaced by signed tap offsets, tail `0.40–0.50 s` `-96.99 -> -39.59 dB` (`+57.40 dB`), `0.50–0.58 s` `-129.97 -> -47.49 dB` (`+82.48 dB`), 40,000-tick run completes cleanly past tick 22,400.
