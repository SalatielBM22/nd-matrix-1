---
# ns4-d83b
title: 'Piano lane without the SMP bus tap: what re-opens the post-stage gates'
status: todo
type: task
priority: normal
created_at: 2026-12-20T13:35:08Z
updated_at: 2026-12-20T13:35:08Z
parent: ns4-tg1t
---

**Context**: Census row piano: the golden smp-key scenario is audible only with the SMP bus tap stand-in (BusTap on DM(0x9404E), ASSUMED) and the paced decode of D283; without the tap the ring closes after about 600 frames because the ARM's own post-recall settle job writes 0.0 to the four SMP post-stage gate words 0x9403E, 0x94042, 0x94046 and 0x9404A at ARM ticks 419 to 443 (golden-audio s22). Against the native render of Astoria Grand the LLE bus tap is 7.4 dB under at the SMP lane and 10.8 dB under at the host (held RMS), mean band shape error 6.4 dB, high band 9.6 dB lower. 155 factory programs have a piano layer.

**Higher Goal**: The piano lane sounds in the LLE without a bus tap, so its level and spectrum can be compared with the native piano path (D331, OQ20).

**Acceptance Criteria**
- [ ] Find the firmware path that re-opens the four gate words after the settle job (PIANO SELECT with a mounted library list, or the program recall event of 0xC00AAA58); record it in golden-audio.
- [ ] smp-key without SMP_BUS_TAP holds the note for the whole key (peak per 250 frames within 3 dB of the tap run).
- [ ] native minus LLE recorded for three piano programs of different families; compared with piano-level-decomposition.

**Out of Scope**: Changing the piano level default (OQ20, ns4-gf6r).

**Summary of Changes**: (fill when completed)
