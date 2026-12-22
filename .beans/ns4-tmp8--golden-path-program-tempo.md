---
# ns4-tmp8
title: 'LLE golden path: opt-in program tempo (OQ87)'
status: completed
type: task
created_at: 2026-12-22T06:40:00Z
updated_at: 2026-12-22T06:40:00Z
---

## Context
`lle_golden` replays a boot log from a 120 BPM program, so arpeggiators step at 120 BPM.

## Higher Goal
LLE runs comparable with the native engine on tempo dependent programs.

## Acceptance Criteria
- [x] Tempo word identified from firmware evidence
- [x] Opt-in override, default pins unchanged, with tests
- [x] Checked on the real images

## Out of Scope
Re-running the arp census; reading the tempo from a `.ns4p` inside `lle_golden`.

## Summary of Changes
`NS4_LLE_TEMPO_BPM` (`golden/tempo.rs`), `lle-arp-census.md` section 6, OQ87 closed.
