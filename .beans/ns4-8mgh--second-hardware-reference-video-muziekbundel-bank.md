---
# ns4-8mgh
title: Second hardware reference video (Muziekbundel Bank A, z0UQuhlwkWI)
status: completed
type: task
priority: normal
---

## Context

The owner sent a second hardware reference video, the Muziekbundel.nl Bank A demo (`z0UQuhlwkWI`), and asked to treat it like the Part A video (Transkun notes, `emu_vs_hw.py`). Issue 940 registers it. The owner reported A:28 Boxxx (missing kick) and A:17 Dual Gates as not matching the hardware.

## Higher Goal

More hardware evidence per program for level and spectrum calibration, without committing any third-party audio or video.

## Acceptance Criteria

- [x] Program map (OLED) for the whole video
- [x] Transkun note stream, numbers only
- [x] 13 clips compared with the emulator (6 piano, 4 B3, Vox, Boxxx, Dual Gates)
- [x] `docs/research/ref-video-z0uqu.md` with observed against measured, tags and follow-ups
- [x] Video registered in `tools/video_ref.py` with a test
- [x] `docs/OPEN-QUESTIONS.md` OQ56

## Out of Scope

Any change to engine defaults (D22); the agy listening step; committing audio, video or frames.

## Summary of Changes

New research note, four data files (stream, program map, segment spec, results), `bank_a_muziekbundel` source in `tools/video_ref.py` plus test, OQ56. Boxxx kick is 25 dB under in the 20 to 120 Hz band with the arpeggiator period matching; Dual Gates 14 dB under with no top end.
