---
# ns4-spl1
title: Split edits reach the firmware zone router
status: completed
type: task
priority: normal
---

## Context

A manual-vs-code audit found the panel and Modern UI Split edits never reached the firmware zone router (`FirmwareRouting::On`), the Modern UI chip overwrote the program's points, snapshots lost the zones, the panel positions were ASSUMED, and the legacy crossfade width disagreed with manual p.40.

## Higher Goal

The keyboard split and zones behave as the manual describes (p.39-40) in both routing modes, through every edit path.

## Acceptance Criteria

- [x] `ProgramEdit::Split` updates `routing.split_active` (`Stage4Engine::set_split`) so Split ON changes the audible zones.
- [x] The Modern UI Split chip toggles only `on` and keeps the notes, flags and crossfades.
- [x] `ProgramState` captures and restores `routing.kb_zone` / `split_active`; Layer Init `All` resets them.
- [x] Panel split positions are the verified table `zone_table::SPLIT_NOTES`.
- [x] Legacy crossfade width is 6 / 12 semitones; label and docs match.
- [x] Specs updated (`morph-and-zones.md`, `control-inventory.md`, glossary).

## Out of Scope

Modern UI layer focus work; TD-13; seeding the panel Split screen from a loaded program.

## Summary of Changes

See the PR. Each fix ships a unit test that failed before it.
