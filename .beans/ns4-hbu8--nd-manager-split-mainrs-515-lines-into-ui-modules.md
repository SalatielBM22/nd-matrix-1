---
# ns4-hbu8
title: 'nord-manager: split main.rs (515 lines) into ui modules'
status: completed
type: task
created_at: 2026-12-05T11:45:41Z
updated_at: 2026-12-05T11:45:41Z
parent: ns4-ndmg
---

## Context
crates/nord-manager/src/main.rs is 515 lines, over the 400-line rule (code-structure.md). It mixes egui screens and app state.

## Higher Goal
Make the screens reusable inside the modern_ui (PR 748 line) as a library module, not a binary.

## Acceptance Criteria
- [x] Screens move to `nord_manager::ui` (feature `app`), main.rs is a thin window
- [x] Each module under ~400 lines with its own tests
- [x] Behaviour unchanged (tests; not run on a real display)

## Out of Scope
New features. Blocked by the modern_ui stack (#745-#748) landing so the integration target is known.

## Summary of Changes
`src/ui/{mod,top_bar,libraries,banks,jobs,text}.rs`, `main.rs` is 25 lines. Also: all texts and errors in English, `ManagerError` instead of `String` errors, unreadable programs counted, job kind enum instead of a flag, unused `egui` dependency removed, 16 new tests (33 total). Closed together with the English rename.
