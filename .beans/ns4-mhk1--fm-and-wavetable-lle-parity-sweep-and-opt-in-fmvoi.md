---
# ns4-mhk1
title: FM and Wavetable LLE parity sweep and opt-in FmVoiceStream 2*F_SY fix
status: completed
type: task
created_at: 2026-12-21T00:14:06Z
updated_at: 2026-12-21T00:14:06Z
parent: ns4-tg1t
---

## Context
Measure native core vs LLE (--master-clock --synth-tap, NS4_LLE_SY_LAYERS=1) for 10 representative FM and Wavetable factory programs (5 each).

## Higher Goal
Close the gap between native nord-core synth engines and the LLE oracle with evidence-backed, opt-in changes (D22).

## Acceptance Criteria
- [x] Pick 10 representative FM and Wavetable factory programs from the 384-program set.
- [x] Render LLE and core (default + opt-in firmware voice) and compare level, bands, shape, onset, envelope, harmonics.
- [x] Trace biggest FM gap (Synth Clarinet) and Wavetable gap (Dreamy Syn Tines) to firmware evidence with provenance tags.
- [x] Implement small opt-in fix (STAGE_RATE = 2 * F_SY in fw_fm/stream.rs) with failing-first test; default audio unchanged.
- [x] Update docs/research/lle-synth-fm-wavetable-gaps.md, docs/OPEN-QUESTIONS.md, docs/ROADMAP.md, docs/DECISIONS.md (D354, renumber on merge).

## Out of Scope
- Changing default audio, flipping D127 or --synth-fw-fm, real-time speed.
- Rewriting FmVoice::select arm[0] across all 5 FM types or decoding the WT SDRAM table loader.

## Summary of Changes
- Swept 5 FM and 5 Wavetable factory programs with lle_engine_run --master-clock --synth-tap --probe (NS4_LLE_SY_LAYERS=1) and ns4 render-patch.
- Fixed FmVoiceStream::next_sample in crates/nord-core/src/synth/fw_fm/stream.rs to step at STAGE_RATE = 2 * F_SY (86,804.6875 Hz) instead of F_SY, verified with failing-first test stream_at_48khz_tracks_midi_60_fundamental_at_261_hz (failed at 130.0 Hz).
- Corrected X_DEFAULT doc comment in fw_fm/voice.rs (DM(-5, I2) is DM(0xC1F91), not DM(0xC1695)).
- Recorded findings in docs/research/lle-synth-fm-wavetable-gaps.md, D354 (renumber on merge), OQ70, and ROADMAP.
