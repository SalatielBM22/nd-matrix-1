---
# ns4-hbu8
title: 'nd-manager: split main.rs (515 lines) into ui modules'
status: todo
type: task
created_at: 2026-12-05T11:45:41Z
updated_at: 2026-12-05T11:45:41Z
parent: ns4-ndmg
---

## Context
crates/nd-manager/src/main.rs is 515 lines, over the 400-line rule (code-structure.md). It mixes egui screens and app state.

## Higher Goal
Make the screens reusable inside the modern_ui (PR 748 line) as a library module, not a binary.

## Acceptance Criteria
- [ ] Screens move to `nd_manager::ui` (feature `app`), main.rs is a thin window
- [ ] Each module under ~400 lines with its own tests
- [ ] Behaviour unchanged (same screenshots / tests)

## Out of Scope
New features. Blocked by the modern_ui stack (#745-#748) landing so the integration target is known.

## Summary of Changes
(pending)
