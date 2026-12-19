---
# ns4-hq3r
title: Boxxx oracle corrections (noise row 1.0, envelope law) through the D22 guards
status: completed
type: task
created_at: 2026-12-19T02:28:22Z
updated_at: 2026-12-19T02:28:22Z
---

## Context
The ORG oracle of Boxxx layer A supports two corrections: white-noise row gain 1.0 and the oracle envelope law (`--synth-fw-adr-law`).

## Higher Goal
Close the Boxxx kick gap (4 to 6 dB after the video offset) without regressing other programs (D22).

## Acceptance Criteria
- [x] 17-clip guard, each correction and both (mean 3.407 / 3.461 / 3.656 / 3.718: fail)
- [x] Boxxx clips of both videos (kick unchanged, 4K clip worse)
- [x] 384-program sweep (14 programs move >3 dB with both; no NaN, no new clipping)
- [x] Guard failed: stay opt-in, flag `--synth-noise-row-oracle`, D335, spec, research note

## Out of Scope
Synth P rows, master stage, layer gain stage.

## Summary of Changes
`render_opts.rs` flag, `sweep_flags.rs` flags, `docs/research/boxxx-oracle-corrections.md` (+ data JSON), D335, synth-engine s4.8.
