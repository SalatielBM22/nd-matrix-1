---
# ns4-l669
title: 'Plugin: the host project keeps the library path and the edits over the program (issue #669)'
status: in-progress
type: task
created_at: 2026-11-28T14:00:00Z
updated_at: 2026-11-28T19:00:00Z
---

## Context
Issue #669: in an AUv2 build in Logic Pro 11 the loaded `.ns4b` and the program edits were not restored when the project reopened. The host state held only the parameters, the library path lived in the per-user `config.json`, and the program load overwrote the restored edits (D218 hold baseline).

## Higher Goal
A host project is self-contained: it reopens with its library, program and edits, with no library bytes in the state (D20, D128).

## Acceptance Criteria
- [x] The state carries the library path, a size and head-hash identity and the armed edit masks (D264)
- [x] A fresh instance reopens the library without the user's `config.json` setting
- [x] A missing path keeps the state, shows `library not found: <path>` and loads once the file appears
- [x] Restored edits win over the reloaded program for the edited groups; a save before the first program load keeps them
- [x] A state restored after the first `initialize` switches to the project's library
- [ ] Verified in Logic Pro 11 / AUv2 on macOS (the reporter will test)

## Out of Scope
- macOS security-scoped bookmark (new dependency, follow-up)
- Persisting edited values no host parameter holds (TD-21)

## Summary of Changes
`nord-plugin`: `library_state.rs`, `library_host.rs`, `auto_library/{follow,worker}.rs`, `loader.rs`, `program_hold/{mod,group}.rs`, `program_overrides.rs`, `editor/library_sync.rs`; `nord-gui` `take_loaded_slot`. Docs: D264, `docs/specs/daw-plugin.md`. PR #701.
