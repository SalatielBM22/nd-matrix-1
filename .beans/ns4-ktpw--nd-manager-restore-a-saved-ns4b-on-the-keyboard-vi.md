---
# ns4-ktpw
title: 'nord-manager: restore a saved .ns4b on the keyboard via Nord Sound Manager'
status: todo
type: task
created_at: 2026-12-05T11:45:40Z
updated_at: 2026-12-05T11:45:40Z
parent: ns4-ndmg
---

## Context
`save` writes a new .ns4b from a plan, but no backup written by nord-manager was restored on hardware. D-level ASSUMEDs in docs/specs/library-manager.md section 3 and 4 (sounds resolved by stem hash not folder; meta.xml accepted by Nord Sound Manager).

## Higher Goal
Trust the manager's output on a real Nord Stage 4.

## Acceptance Criteria
- [ ] Factory backup: move/rename/clear a program, save, restore with Nord Sound Manager, program appears
- [ ] Place a program from a .ns4pbundle with its piano/sample, restore, it plays with its sounds
- [ ] Export a .ns4pbundle, drag into Nord Sound Manager, it imports
- [ ] Turn the ASSUMED tags into VERIFIED (or fix) and record in docs/research/

## Out of Scope
GUI work.

## Summary of Changes
(pending)
