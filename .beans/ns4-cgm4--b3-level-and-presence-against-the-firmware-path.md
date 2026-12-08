---
# ns4-cgm4
title: B3 level and presence against the firmware path
status: todo
type: task
priority: normal
created_at: 2026-12-08T13:00:02Z
updated_at: 2026-12-08T13:00:02Z
---

## Context
B3 sits +3.6 dB over the LLE clip-equivalent, presence -3.0 / brilliance +1.3 dB on the merged note stream, 1.5 to 3 kHz lines absent (peakiness 11.8 against 22.0 dB); the census shows the lane far below native in 5 of 26 organ programs (Windhoek B3 II -17.3 dB). audio-remaining rows 3, 9, 23, 25; D220, D225. Brief: `C:\tmp\audio-prompts\next\10-b3-level-and-presence.md`.

## Higher Goal
Native B3 and the other organ models match the firmware path in level and presence.

## Acceptance Criteria
- [ ] Gap table for the 26 organ programs, native against LLE lane (`tools/compare_core_lle.py` convention), cause per program
- [ ] Opt-in fix for what the evidence supports, with before/after numbers and tags (VERIFIED / EMPIRICAL / ASSUMED)
- [ ] `B3Wheels` flip criterion (D225) reported against the numbers, decision left to the owner
- [ ] Tests, spec, decision, honest list of what stays open

## Out of Scope
Leslie speed, `b3_bass_fw`, `farfisa_fw` while other PRs are open; inventing a hardware clip.
