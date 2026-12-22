---
# ns4-d8sp
title: 'One file per decision, so parallel PRs stop conflicting'
status: completed
type: task
priority: normal
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-22T12:00:00Z
---

## Context
Every PR edited the same two places of `docs/DECISIONS.md` (index table, end of file), so each merge made the other open PRs conflict.

## Higher Goal
Parallel lanes merge without hand-resolving the decision log.

## Acceptance Criteria
- [x] One file per decision under `docs/decisions/`, text moved verbatim, duplicate numbers kept.
- [x] A new decision takes its PR number.
- [x] No committed index; `tools/decisions_index.py` prints it.
- [x] Links rewritten and checked by `tools/check_decisions.py`.

## Out of Scope
`OPEN-QUESTIONS.md`, `ROADMAP.md` layout, migrating the open PRs.

## Summary of Changes
397 decision files, static `docs/DECISIONS.md`, new index script, rewritten check, tests and baseline, updated rules and skills.
