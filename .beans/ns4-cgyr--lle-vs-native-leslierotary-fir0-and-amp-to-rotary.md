---
# ns4-cgyr
title: LLE vs native Leslie/rotary FIR0 and Amp To Rotary comparison
status: completed
type: task
priority: normal
created_at: 2026-12-20T23:38:31Z
updated_at: 2026-12-21T00:02:47Z
parent: ns4-tg1t
---

## Context
The organ >2 kHz gap vs the LLE comes from native-only stages (key click, percussion, crosstalk, FX rack) that the pre-FX LLE organ lane lacks. The LLE Leslie/rotary FIR0 and Amp To Rotary path have not yet been compared head-to-head against native fx.rs on identical input.

## Higher Goal
Establish LLE as the offline oracle for the Nord Stage 4 rotary/Leslie and Amp To Rotary signal paths, tracing every significant discrepancy to firmware behaviour.

## Acceptance Criteria
- [x] Map where rotary/Leslie and amp models run in the SHARC/ARM firmware, which parameters feed them, and how ARM/EDT sets them.
- [x] Render a held organ chord through the LLE/oracle Leslie FIR0 path (rotary on/off, slow/fast) and through native fx.rs on identical input; compare level, spectrum by band, AM/doppler modulation depth/rate, and FIR0 response.
- [x] Trace the largest differences to firmware behaviour and tag VERIFIED/EMPIRICAL/ASSUMED.
- [x] Decide on opt-in native correction (no code change: opt-in `--leslie firmware` + `NS4_LESLIE_TAIL` already exist and D22/D136 guard is unmet; findings and next steps documented).
- [x] Update docs/specs, new docs/research note, docs/OPEN-QUESTIONS.md, docs/ROADMAP.md, docs/DECISIONS.md (D356, renumber on merge).
- [x] All CI quality gates pass, commit with -s, open PR ready with @codex review.

## Out of Scope
- Real-time speed optimizations (offline fidelity only).
- Changing any default engine behaviour or render_hash.
- Merging the PR.

## Summary of Changes
- Added `crates/nord-tools/src/bin/leslie_amp_compare/` (`main.rs`, `measure.rs`, `runners.rs`; each with unit tests, no firmware bytes committed) to compare `FwLeslieE40` + 402-tap `FIR0` (`NS4_LESLIE_TAIL`), 32-tap SW-only, `PASS_RESET8`, native `OrganLayer::process_external_rotary`, and `LayerFxChain` (`ToRotary`, `Twin`, `JC`, `Small`, engine vs firmware amp) on identical chord and impulse inputs.
- Added `docs/research/lle-leslie-amp-compare.md` with full tables, per-band deltas, FIR0 impulse responses, and firmware-traced causes.
- Added D356 (`proposed, renumber on merge`) in `docs/DECISIONS.md`, cross-references in `docs/specs/effects-and-routing.md`, `docs/OPEN-QUESTIONS.md` (OQ42), and `docs/ROADMAP.md`.
