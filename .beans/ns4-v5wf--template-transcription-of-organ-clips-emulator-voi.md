---
# ns4-v5wf
title: Template transcription of organ clips (emulator voice as dictionary)
status: completed
type: task
created_at: 2026-12-19T03:47:55Z
updated_at: 2026-12-19T03:47:55Z
---

## Context
Transkun reports sounding pitch on organ clips and re-triggers held keys; Dettato is no better on pianos.

## Higher Goal
A note source for organ hardware clips that names the pressed keys.

## Acceptance Criteria
- [x] tools/template_transcribe.py with synthetic-tone tests (8)
- [x] Keys confirmed by fingertip on B3 Old Forest (34 notes) and coverage scored (tools/note_coverage.py, 4 tests)
- [x] Results on 5 organ clips with limits stated (circular score, test-split tuning clip left out of the headline)

## Out of Scope
Confirmed keys on the other organ clips; adding the source to emu_vs_hw --events-from; piano or synth clips.

## Summary of Changes
tools/template_transcribe.py, tools/note_coverage.py and their tests, docs/research/organ-template-transcription.md, docs/research/data/organ_template_results.json.
