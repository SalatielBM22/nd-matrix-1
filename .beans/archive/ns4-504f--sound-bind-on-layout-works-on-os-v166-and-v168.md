---
# ns4-504f
title: 'Sound bind on Layout: works on OS v1.66 and v1.68'
status: completed
type: task
priority: high
created_at: 2026-12-08T13:00:00Z
updated_at: 2026-12-17T03:24:00Z
---

## Context
`crates/nord-lle/src/sound_bind.rs` hooks seven ARM addresses fixed to OS v1.66 with no guard; on v1.68 they point at other code and the sound library bind silently does nothing (predicted from the address map in `docs/research/os-version-agnostic-loading.md` s4, never run). Brief: `C:\tmp\audio-prompts\next\08-sound-bind-layout-v168.md`.

## Higher Goal
Everything loads from the user's OS update file regardless of version (1.66, 1.68), failing loudly instead of silently.

## Acceptance Criteria
- [x] The seven addresses live in `anchors.txt` / `Layout`; the bind and the `sy_flash_*` tests read them from there
- [x] A missing anchor fails with the field name
- [x] Tests on synthetic images and on both real images (return early without files)
- [x] The v1.68 mapped addresses are found by anchor, not typed in
- [x] FFS flash mount (PRs 862, 864, 874) runs on v1.68 or the failure is reported honestly

## Out of Scope
Bass, Farfisa, Leslie files; probe scripts.

## Summary of Changes
- `crates/nord-arm/src/machine/layout/`: added `file_read`, `dir_lookup`, `sound_loader`, `sound_select`, `gpio_poll_pc`, `status_poll_pc`, and `sound_manager_vtable` (discovered structurally as the unique word-aligned occurrence of `sound_loader`, analogous to `find_init_array`) to `Layout`, `discover.rs`, `known.rs`, `testimg.rs`, `tests.rs`, and `anchors.txt` (generated from v1.66, discovered on v1.68, then regenerated across both).
- `tools/arm_layout.py` & `tools/tests/test_arm_layout.py`: synced with the 34-field `Layout` and `sound_manager_vtable`.
- `crates/nord-lle/src/sound_bind.rs` & `sample_bind.rs`: read all 7 addresses from `m.layout.*` with `sound_addrs` failing loudly naming any zeroed field; added synthetic, shifted-layout, missing-field, and real-image (v1.66 + v1.68) tests.
- `crates/nord-lle/tests/`: updated `sy_flash_common`, `ffs_mount_smp`, `ffs_library_list`, `sy_flash_ffs`, `sy_real_flash`, and `sy_sample_flash` to read `m.layout.*`. (FFS flash mount tests compile; not executed on v1.68 locally because `NS4_LLE_DIR` / `eeprom-sample.bin` is absent.)
