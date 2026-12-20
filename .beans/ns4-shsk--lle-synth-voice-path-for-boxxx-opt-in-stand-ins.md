---
# ns4-shsk
title: LLE synth voice path for Boxxx (opt-in stand-ins)
status: in-progress
type: task
created_at: 2026-12-20T13:54:28Z
updated_at: 2026-12-20T13:54:28Z
---

**Context.** `lle_golden` lanes `pno-key`/`sy-key` are silent for A:28 Boxxx. Trace in docs/research/lle-synth-voice-path.md.

**Higher Goal.** Compare the native synth with the firmware end to end.

**Acceptance Criteria**
- [x] Trace why no synth voice reaches the DSP (arp position read 0xC0011B60 not hooked; no mix stage)
- [x] Opt-in stand-ins `--master-clock`, `--synth-tap`, tagged ASSUMED
- [x] Non-zero host peak for Boxxx with held key and arp, layer A level measured
- [x] AGENTS.md checks pass after the last edit (pytest: 1 unrelated installer test fails on this stale base)

**Out of Scope.** A live return layer, the real mix/gain/pan stage, why layer A cutoff/envelope do not shape the voice.

**Summary of Changes.** See D340 and the research note.
