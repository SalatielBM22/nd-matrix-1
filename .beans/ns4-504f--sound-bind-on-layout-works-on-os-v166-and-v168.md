---
# ns4-504f
title: 'Sound bind on Layout: works on OS v1.66 and v1.68'
status: todo
type: task
priority: high
created_at: 2026-12-08T13:00:00Z
updated_at: 2026-12-08T13:00:00Z
---

## Context
`crates/nord-lle/src/sound_bind.rs` hooks seven ARM addresses fixed to OS v1.66 with no guard; on v1.68 they point at other code and the sound library bind silently does nothing (predicted from the address map in `docs/research/os-version-agnostic-loading.md` s4, never run). Brief: `C:\tmp\audio-prompts\next\08-sound-bind-layout-v168.md`.

## Higher Goal
Everything loads from the user's OS update file regardless of version (1.66, 1.68), failing loudly instead of silently.

## Acceptance Criteria
- [ ] The seven addresses live in `anchors.txt` / `Layout`; the bind and the `sy_flash_*` tests read them from there
- [ ] A missing anchor fails with the field name
- [ ] Tests on synthetic images and on both real images (return early without files)
- [ ] The v1.68 mapped addresses are found by anchor, not typed in
- [ ] FFS flash mount (PRs 862, 864, 874) runs on v1.68 or the failure is reported

## Out of Scope
Bass, Farfisa, Leslie files; probe scripts.
