---
# ns4-pwo6
title: Organ FX1 bus on hardware and whether K is still needed (OQ86)
status: completed
type: task
priority: normal
created_at: 2026-12-22T17:08:20Z
updated_at: 2026-12-22T17:37:38Z
parent: ns4-4qrk
---

**Context**: PR 1183 read the verified organ chain against the firmware piano chain plus the FX1 SMP words inside the video's range without K, but the organ's FX1 bus was untraced (OQ86).

**Higher Goal**: know whether the empirical organ gain K = 2.8 is still needed (OQ24).

**Acceptance Criteria**:
- [x] The FX1 input words the organ lane reaches, and its per-bus gain, are traced or shown untraceable.
- [x] The SMP reading past the DAC clip is checked.
- [x] Both engines rendered with the resulting gains and the video level tool re-run.
- [x] Research note says whether K is still needed; OQ86 updated.

**Out of Scope**: any default change (needs the owner's approval); hardware recordings.

## Summary of Changes

- The organ reaches FX core 1 on the ungated strip word `+0x68` at unity, with no per-bus word (`docs/research/organ-fx1-bus.md`).
- The SMP "past the DAC clip" reading was wrong: it left out the hold gain and counted the muted voice.
- The video level tool renders the piano with the FX1 SMP words; verdict: `K` is not an FX1 gain and stays next to the default piano. No default changed.
