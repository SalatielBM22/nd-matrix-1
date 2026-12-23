---
# ns4-7hud
title: 'Organ lanes: percussion step, B3 lane high band, Farfisa level law'
status: todo
type: task
priority: normal
created_at: 2026-12-20T13:35:09Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-tg1t
---

**Context**: Census rows organ_b3, organ_farfisa and organ_pipe: (1) the LLE lane adds no percussion partial, only the shared drawbar word step of -2.0 dB on the 4' and 2' lines (VERIFIED, core-vs-lle-audio s9), while the native B3 adds +12 to +14 dB and lacks the step; --b3-percussion-gain on moves only 5 programs. (2) the B3 lane high band (2 to 8 kHz) of the LLE is 40.5 dB under the native default and the constant +6.2/+6.5 dB gain of the lane over the opt-in sources is unexplained. (3) Farfisa: native is 5.2 dB over the LLE lane and 24.3 dB over the plain host, and the organ level law does not reach the Farfisa bus (organ-level-per-engine finding 3).

**Higher Goal**: The native organ lanes follow the firmware lane in partial structure and level for B3, Vox, Farfisa and Pipe, within 1 dB per engine.

**Acceptance Criteria**
- [ ] Percussion: explain the native +12 dB against the lane's none (stage that sounds the block) and port the -2.0 dB shared-word step as a tested opt-in; VERIFIED tag with a test.
- [x] Explain the B3 lane high band (core adds key click, vibrato sidebands, drive?) with percussion, vibrato and FX off on both. (2026-12-23: [organ-hf-gap](../docs/research/organ-hf-gap.md) s2, D345: key click, FX rack, percussion and crosstalk; the bare native source is within 0.2 dB (2 to 8 kHz) of the lane. The constant lane gain over the opt-in sources noted in Context is not covered.)
- [ ] Farfisa: trace why the level law does not reach the default bus; compare on more than two programs.
- [ ] Census rows re-run; per-engine lane gap recorded.

**Out of Scope**: OQ24 clip level; default flips.

**Summary of Changes**: (fill when completed)

## 2026-12-23
- Percussion: the block is consumed by the B3 processor `0x121E2B` ([organ-percussion-consumer](../docs/research/organ-percussion-consumer.md)); the processor stage and the firmware weights are ported opt-in (PRs #1175, #1186, #1189). The -2.0 dB shared-word step is not separately ported: it is the generator's n-th write rule, not a fixed dip ([organ-percussion-path](../docs/research/organ-percussion-path.md)).
- Farfisa: compared on 10 programs and the words named (PR #1028, [organ-farfisa-register-words](../docs/research/organ-farfisa-register-words.md)); a native tab-weight stage is still missing.
