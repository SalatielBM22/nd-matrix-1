---
# ns4-fsm1
title: 'LLE oracle: sample layers with an octave shift play another pitch'
status: todo
type: task
priority: normal
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22): for a SAMPLE layer with a non-zero octave the LLE does not play the pitch the program asks for, so 39 factory programs cannot be compared. `Upright Bass` (octave -1, note 60): native 131 Hz, LLE two octaves above with the fixed pitch entry, one with `--sy-pitch-link`. With effects off, the sample-only colour median is 5.6 dB at octave 0, 27.1 at negative and 11.3 at positive octaves. The largest effects-off colour gaps at octave 0 are Wind Section 1 (22.0 dB, stand-in sample), Stereo AnaStr II (17.5) and Mellotron Voices (11.3). EMPIRICAL; whether `sample_bind_at` picks the wrong zone is not checked.

## Higher Goal
A sample oracle that is right for every factory program.

## Acceptance Criteria
- [ ] The cause of the pitch difference is shown on the images
- [ ] A test binds a shifted layer and reads the expected pitch
- [ ] The 39 programs are measured and the census rerun

## Out of Scope
Native sample engine changes.

## Summary of Changes
None yet.

(2026-12-23: sample layers in progress in a parallel session; text not re-audited.)
