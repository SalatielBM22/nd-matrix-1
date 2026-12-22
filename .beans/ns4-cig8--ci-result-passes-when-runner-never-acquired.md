---
# ns4-cig8
title: 'CI result passes when a job never got a runner'
status: completed
type: bug
priority: high
created_at: 2026-12-22T12:10:00Z
updated_at: 2026-12-22T12:10:00Z
---

## Context
On `main` runs 51038857323 and 51041077485 both macOS jobs failed with "The job was not acquired by Runner", and `CI result` still passed: their result is `abandoned`, and the gate only rejected `failure` and `cancelled`.

## Higher Goal
`CI result` can be required alone by branch protection.

## Acceptance Criteria
- [x] The gate passes only on `success` and `skipped`
- [x] A test runs the gate script with `abandoned`, `failure` and `cancelled`

## Out of Scope
macOS runner capacity.

## Summary of Changes
`ci.yml` `ci-result` uses an allow-list; `tools/tests/test_ci_result_gate.py`.
