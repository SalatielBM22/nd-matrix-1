---
# ns4-7hud
title: 'Organ lanes: percussion step, B3 lane high band, Farfisa level law'
status: todo
type: task
priority: normal
created_at: 2026-12-20T13:35:09Z
updated_at: 2026-12-20T13:35:09Z
parent: ns4-tg1t
---

**Context**: Census rows organ_b3, organ_farfisa and organ_pipe: (1) the LLE lane adds no percussion partial, only the shared drawbar word step of -2.0 dB on the 4' and 2' lines (VERIFIED, core-vs-lle-audio s9), while the native B3 adds +12 to +14 dB and lacks the step; --b3-percussion-gain on moves only 5 programs. (2) the B3 lane high band (2 to 8 kHz) of the LLE is 40.5 dB under the native default and the constant +6.2/+6.5 dB gain of the lane over the opt-in sources is unexplained. (3) Farfisa: native is 5.2 dB over the LLE lane and 24.3 dB over the plain host, and the organ level law does not reach the Farfisa bus (organ-level-per-engine finding 3).

**Higher Goal**: The native organ lanes follow the firmware lane in partial structure and level for B3, Vox, Farfisa and Pipe, within 1 dB per engine.

**Acceptance Criteria**
- [ ] Percussion: explain the native +12 dB against the lane's none (stage that sounds the block) and port the -2.0 dB shared-word step as a tested opt-in; VERIFIED tag with a test.
- [ ] Explain the B3 lane high band (core adds key click, vibrato sidebands, drive?) with percussion, vibrato and FX off on both.
- [ ] Farfisa: trace why the level law does not reach the default bus; compare on more than two programs.
- [ ] Census rows re-run; per-engine lane gap recorded.

**Out of Scope**: OQ24 clip level; default flips.

**Summary of Changes**: (fill when completed)
