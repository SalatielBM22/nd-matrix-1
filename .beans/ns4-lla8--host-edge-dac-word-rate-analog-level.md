---
# ns4-lla8
title: 'Host edge: DAC word, rate, analog level'
status: todo
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A08 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The host buffer holds the FX master floats (negated sum times `g`, float full scale 0.4995) at the DSP frame rate (`runner/fx_run.rs:66,67,82,83`, `runner/audio_bus.rs:230-232`, `docs/specs/lle-engine.md`). The DAC word is `fix(clip(2 x, 0.999)) * 2^31` (VERIFIED run, `docs/research/piano-receiver-scale.md:16-19`), so the host float is half the DAC fraction and unclipped. There is no resampling to the host rate and no analog stage. `DM(0xB6518)` is 0 in the image and set by the ARM. OQ20 keeps `2^31` as the SMP receiver full scale `ASSUMED`. `hardware-and-dac-analysis.md` names a CS4392, `hardware-architecture.md` a PCM1791A.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] The host edge applies the VERIFIED DAC conversion (or documents why not); a test pins `0x40000000` for 0.25, `0xCCCCCCC0` for -0.2 and `0x7FDF3B80` at the clip
- [ ] A resampler from 43,402.34 Hz to the host rate with a stated filter and error bound
- [ ] The ARM master level writer (`piano-receiver-scale.md` s5) reaches `DM(0xB6518)` in the engine; the level at defaults is documented
- [ ] The DAC part is identified from a board photo; dBu per DAC fraction is measured with a calibrated input, or listed in `docs/OPEN-QUESTIONS.md`
- [ ] OQ20 `2^31` is retagged or kept with the new evidence
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
The HLE `MasterBus`. Host-rate conversion in the plugin beyond the resampler.
