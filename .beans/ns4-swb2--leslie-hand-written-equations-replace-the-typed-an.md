---
# ns4-swb2
title: 'Leslie: hand written equations replace the typed and tagged generated files (D302 exception)'
status: todo
type: task
priority: normal
created_at: 2026-12-08T13:18:15Z
updated_at: 2026-12-08T13:18:15Z
---

## Context
D302 (PR 879) tracks `fw_leslie_typed_a..e.rs`, `fw_leslie_typed_callee.rs` and `tools/fx_leslie_typed_gen.py`, generated straight-line translations of the firmware Leslie, as a temporary D128 class B exception (owner decision relayed 2026-12-08). The older `fw_leslie_main_*.rs` and `fw_leslie_callee.rs` of the tagged port are the same kind. The 0.8 ms engine block budget is still not met (the Leslie processor is about 0.5 ms per block).

## Higher Goal
Reach the 0.8 ms block budget with no firmware-derived file tracked (D20, D128), using the D299 / D300 method: hand written equations with untyped registers and direct memory, written section by section.

## Acceptance Criteria
- [ ] Hand written Leslie equations for the whole routine (about 1,900 steps), estimate 3 to 5x cheaper per call (D300), added section by section
- [ ] Output and full state bit identical against the typed port after every call (single precision and 40 bit), goldens and fingerprints pass
- [ ] `fw_leslie_typed_*.rs`, `fw_leslie_main_*.rs`, `fw_leslie_callee.rs`, `tools/fx_leslie_typed_gen.py` and its test are deleted, and the exception is removed from D302, D128 and the inventory
- [ ] Block time measured against the 0.8 ms budget and recorded in `docs/research/fw-leslie-speed.md`, met or not
- [ ] `python tools/check_tests.py`, `python tools/check_fw_derived.py` and the checks of `AGENTS.md` pass

## Out of Scope
Other firmware stages; flipping any default; committing firmware bytes or listings.
