---
# ns4-wcb1
title: 'Audio-thread spikes: build firmware reverbs and FX stages with the engine (#654, #691)'
status: completed
type: bug
priority: high
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Issues #654 and #691 report crackling and high load. The plugin's first `process()` block built seven multi-tap firmware reverbs on the audio thread (D410 made them the default) and Mod 1 / Mod 2 stages were built on first use (TD-18).

## Higher Goal
No allocation or lazy initialisation on the audio thread, so no worst-block spike from it.

## Acceptance Criteria
- [x] Plugin `process()` and the standalone callback make 0 allocator calls from the first block (tests that fail without the fix).
- [x] Output bit identical (`ns4 bench` hashes, render tests).
- [x] Worst-block numbers measured before and after (D480).

## Out of Scope
Steady-state DSP cost (#691), engine construction time, `reset()` (D442), flush to zero (D441).

## Summary of Changes
Reverbs and FX stages reserved by `reserve_audio_stages` (now also in the plugin), re-initialised in place, multi-tap page table shared. D480.
