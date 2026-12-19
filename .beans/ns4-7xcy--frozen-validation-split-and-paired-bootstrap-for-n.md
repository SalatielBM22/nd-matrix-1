---
# ns4-7xcy
title: Frozen validation split and paired bootstrap for note sources
status: completed
type: task
created_at: 2026-12-19T03:15:01Z
updated_at: 2026-12-19T03:15:01Z
---

## Context
Note-source comparisons rest on 14 clips and one render each, with about 1.4 points of source noise.

## Higher Goal
Decide whether a transcriber or fine-tune is better without chasing noise.

## Acceptance Criteria
- [x] Deterministic split by program kind, test part frozen in docs/research/data/validation_split.json
- [x] Paired bootstrap and verdict against the noise floor, with tests
- [x] First use documented (Dettato vs Transkun: no difference)

## Out of Scope
New hardware clips, labels, fine-tuning.

## Summary of Changes
tools/note_source_eval.py, tools/tests/test_note_source_eval.py, docs/research/note-source-validation.md, docs/research/data/validation_split.json.
