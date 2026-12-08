---
# ns4-ciwx
title: SAMPLE voice starts but SY ring stays silent (7 programs)
status: completed
type: task
created_at: 2026-12-07T19:34:33Z
updated_at: 2026-12-07T19:34:33Z
---

**Context**
Chain tap census rerun (PR 871, docs/research/chain-tap-census.md, audio-remaining row 24).

**Higher Goal**
Close the census gap causes.

**Acceptance Criteria**
- [x] Oo Pad Whl, Hangar Choir, Pillow Fight, Helium Whl, Bell Strings, Glass Pad, Unclocked Pad. Brief: docs/research/chain-tap-census-followups.md
- [x] Cause per program, opt-in fix or research note, census rerun

**Out of Scope**
Default flips without the owner's OK.

**Summary of Changes**
- Cause: 6 of 7 (Oo Pad Whl, Hangar Choir, Pillow Fight, Helium Whl, Bell Strings, Glass Pad) have no sample on synth layer A; the ARM sends the voice output frame word `DM(0x92433)` = 2 x layer (2 for B, 4 for C), the chain tap reads words 0 and 1 only. Unclocked Pad starts no voice in the census hold (layer B arpeggiator at 16 bpm); follow-up ns4-9qat.
- Fix (opt-in, defaults unchanged): `sharc-live --sy-slots N`, chip spec token `slots`, `tools/sy_slot_census.py`; 6 of 6 reach the ring, control bit identical. Decision D301, note docs/research/sample-sy-slots.md, spec section in lle-engine.md.
- Not verified: the downstream consumer of frame words 2 to 5 (LLE bus gap, ns4-n14d), level (stand-in sample), hardware.
