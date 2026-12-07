---
# ns4-ndmg
title: Offline library manager (Gerenciador ND)
status: in-progress
type: feature
priority: normal
created_at: 2026-12-03T03:05:00Z
updated_at: 2026-12-05T11:45:39Z
---


## Context
Organizing programs and importing Sound Manager bundles needs Nord Sound Manager with the instrument connected. The core crate already reads and rewrites backups (`backup_store`, `backup_writer`) and resolves program sounds by hash.

## Higher Goal
A separate app that organizes backups and bundles without the instrument; later the home of format conversions (other instruments' programs, `.nsmp3`).

## Acceptance Criteria
- [x] Opens `.ns4b` (first = base) and Nord bundles; lists programs with slot and sounds used
- [x] Place from any library, move / swap, rename, clear; pending changes highlighted
- [x] Save as a new `.ns4b`, copying the pianos / samples a placed program needs
- [x] Export chosen programs as `.ns4pbundle` with `meta.xml`
- [x] English code and texts (Portuguese name kept as alias); typed errors; tests for every module; spec `docs/specs/library-manager.md`
- [ ] Saved backup restored on the keyboard with Nord Sound Manager (`ns4-ktpw`)

## Out of Scope
USB transfer; Live slots and preset banks; converting other instruments' programs and `.nsmp3`.

## Origin
From kalvinviana/nd-4- PRs 1 and 2 (author kalvinviana, sign-offs kept). Later fork PRs (sound folder, packs, 3D, single window, settings) are split into follow-ups, see children.

## Summary of Changes
New crate `crates/nord-manager` (`library.rs`, `plan.rs`, `save.rs`, `bundle.rs`, `main.rs`), workspace member, spec and index entries, ARCHITECTURE layout line.
