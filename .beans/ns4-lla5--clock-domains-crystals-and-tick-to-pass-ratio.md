---
# ns4-lla5
title: 'Clock domains: crystals and tick to pass ratio'
status: todo
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A05 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

Passes per ARM tick are `1,388,875 / 1,536,000` (`crates/nord-lle/src/clock.rs:10-19`): a 24 MHz ARM timer input (tick 24 kHz) against a DSP frame rate `F = 44.444 MHz / 1024` and 2 frames per pass (`runner/system.rs:12,24,26`). `F` and the 24 kHz tick are `VERIFIED` in firmware (`docs/research/dsp-frame-rate.md` s1, `arm-tick-timers.md` s1); the crystals are not read (`dsp-frame-rate.md` s4, `arm-tick-timers.md` s5). `docs/research/hardware-architecture.md:24,53-58` still lists a 24.576 MHz crystal and 48 kHz. The two clocks are independent, so the long-run ratio is a hardware property. The host buffer is at `F` with no resampling.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] Crystal markings of the ARM and audio clocks are read from board photos or measured; the result corrects `hardware-architecture.md` or is listed open
- [ ] `F` is checked with the pitch of a held tone in an existing hardware clip (about 0.1 cent over 10 s) and recorded
- [ ] The ARM tick against wall time is measured from the arpeggiator step period in the hardware arp video (`docs/research/data/arp-video-onsets.json`), with the error
- [ ] `clock.rs:10-19`, `system.rs:12,24,26`, `tools/arm_dsp_link.py` are retagged: `F` VERIFIED with its source, frames per pass VERIFIED for the PNO lane pair (`pno-full-pass.md` s1), the crystal ratio EMPIRICAL or ASSUMED with a bound
- [ ] A decision on drift between the two clocks is recorded (nominal ratio or not)
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
The HLE sample rate. Resampling to the host rate (`ns4-lla8`).
