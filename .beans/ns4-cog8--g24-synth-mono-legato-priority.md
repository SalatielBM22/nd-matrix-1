---
# ns4-cog8
title: 'Synth audit G24: Mono, legato and voice priority semantics unverified'
status: todo
type: task
priority: low
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G24 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Mono, legato and voice priority semantics unverified. Rank 16 of 34: 60 factory programs, 86 sounding layers, audibility 3 of 5, score 180.

Now: `mono = mono or legato`, constant-rate glide, priority only in mono (`synth_params.rs:164-170`, `voice_alloc.rs:22-77`, untagged); the ARM voice-mode logic was not recovered ([synth-voice-control](../docs/research/synth-voice-control.md)).

Why this audibility: 86 layers use Mono, Legato or a priority; the retrigger and glide rules are plausible but unverified.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: ARM voice-mode handling: retrigger, envelope state and priority in mono and legato.
- [ ] LLE trace taken (or recorded as not needed): ARM0 harness: overlapping note sequences with `kVoiceMode` 1, 2 and `kVoicePrio` 0..2.
- [ ] Hardware recording compared (or recorded as not available): Legato run of three overlapping notes with a slow attack.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Rewrite the rules from the trace.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/synth-voice-control.md`.
