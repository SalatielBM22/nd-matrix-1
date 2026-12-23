---
# ns4-7l7r
title: 'Host-rate dependence: 24 programs change over 3 dB or 500 Hz at 96 kHz'
status: in-progress
type: task
priority: high
created_at: 2026-12-18T22:05:12Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s5: at 96 kHz 24 programs (145 over 1 dB or 250 Hz) differ from the 48 kHz render (J3 Soul Lead +10.7 dB, Dramatic Opening +9.2 dB, Classic Wah Clav -7.4 dB); 1 at 44.1 kHz. 13 clear with --legacy-fx-ports, 8 more with --legacy-all, 3 stay. OQ61.

**Higher Goal**: output independent of the host rate (the hardware has one rate); no hardware clip needed.

**Acceptance Criteria**
- [x] Per-program bisect (default flag, FX port) for the 24 programs, table in docs/research/host-rate-census.md
- [x] Stages whose recurrence follows the host rate fixed: the whole FX chain runs at 48 kHz behind `CanonRate` (D329); 48 kHz bit-identical
- [ ] fw_parity_sweep --rates 44100,96000 shows no program over 3 dB or 500 Hz: 96 kHz 24 to 6 (five are the Ladder24 law of PR 948, one is Danceflr Peak MW, firmware synth strip), 44.1 kHz stays 5 (centroid only: air band, sample layers)
- [ ] Re-run after PR 948 (Ladder24 host-rate defect) merges
- [ ] Follow-up: Danceflr Peak MW synth strip (`--synth-chain legacy` clears it, `--synth-p off` cuts it to 1.4 dB)

**Out of Scope**: changing a default for tone reasons (D22).

## Summary of Changes

`fx/canon_rate.rs` (`CanonRate`), `LayerFxChain::new` / `new_native`, D329, spec `effects-and-routing.md`, [host-rate-census](../docs/research/host-rate-census.md). Unit tests: `fx/tests_canon_rate.rs` (EQ, delay and reverb, tremolo rate at 44.1, 48 and 96 kHz, with a negative control that sees the old defect) and `fx/canon_rate.rs` (flat to 16 kHz within 0.05 dB, per-frame one-pole equal at every host rate, latency).

2026-12-23: #948 (D337) is merged and D363 made the exact Ladder24 pole the default, but no re-run of the rate sweep is recorded in [host-rate-census](../docs/research/host-rate-census.md). Remaining: that re-run and the Danceflr Peak MW follow-up.
