---
# ns4-58cz
title: 'Organ: Vox model (and organ source) too bright above 3 kHz vs hardware clip'
status: todo
type: task
created_at: 2026-11-12T03:49:33Z
updated_at: 2026-11-12T03:49:33Z
parent: ns4-trkb
---

## Context
A:84 Vintage Vox J3 (organ Vox model, Twin amp): with the amp switched off the emulator is +4.3 dB (3..8 kHz) and +3.2 dB (8..20 kHz) above the hardware recording that includes the Twin (docs/research/hardware-audio-reference-fx.md). The manual says Twin only adds treble, so the organ source itself is too bright by at least that much.

## Acceptance Criteria
- [ ] Confirm on other organ clips (Tiny Transistor, B3 programs)
- [ ] Find the cause in organ.rs (Vox waveform harmonics / percussion / key click)
- [ ] Re-run A:84 comparison after the fix

## Out of Scope
Cabinet voicings.

## Progress (feat/organ-vox-complete)
Vox oracle criterion met (start phases, 36-sine bank, instant weights; docs/research/organ-vox-start-state.md). Video check still fails: mid +4.2 dB, RMS -5.9 dB, crest 29.4 vs 16.1 dB (legacy key click, unknown level L). Remains opt-in.

## Progress (feat/vox-tone-word)
Vox tone word (drawbar 9) = output stage gain targets DM(0x95FC6/7), VERIFIED from the ARM listing (tools/arm_vox_tone.py); presence -6.3 to +0.8, brilliance -9.2 to +3.1 dB re RMS on the Vintage Vox J3 clip, opt-in (D285, docs/research/organ-vox-tone.md). Open: level K (RMS +4.9 dB), owner OK for the default flip, LLE confirmation of the ARM write.

## Progress (feat/vox-default-fw)
Owner OK 2026-12-06 ("Yes, default"): D292 makes the Vox firmware path (tone word, K = 1.7 EMPIRICAL) the default organ source; --legacy-vox opts out. The ~10 dB class gap to the clip stays in OQ24 (chain law -6.0 / -6.8 dB, shared K = 2.8 +11.1 dB over chain).

## Progress (status check, 2026-12-22)
The tone word (D285), the Twin amp and the Vox default flip (D292) are on `main`; `tools/arm_vox_tone.py` on OS v1.66 matches `TONE_TARGETS` (9 of 9). Nothing further to port; the downstream level needs a hardware capture (docs/research/b3-vox-presence-status.md).
