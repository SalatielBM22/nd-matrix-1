---
# ns4-bndl
title: Open Nord Sound Manager bundles (.ns4pbundle) in the GUI
status: in-progress
type: task
priority: normal
created_at: 2026-12-03T02:40:00Z
updated_at: 2026-12-05T11:45:40Z
---


## Context
Signature sound banks from Nord ship as `.ns4pbundle` files (Stage 4) and as bundles of other instruments (`.ns3fb`, `.np4pbundle`, `.np5pbundle`, `.ne6pbundle`, `.ng2pbundle`, `.nw2pbundle`). The GUI accepted only `.ns4b` in the file dialog filter, drag and drop, the Settings window and the command line, so a bundle could not be opened although the archive reader already reads it (same `ZIP_STORED` PKZIP container).

## Higher Goal
Users can play the programs, pianos and samples of the sound banks they own without unpacking them by hand.

## Acceptance Criteria
- [x] One list of library extensions (`file_picker::LIBRARY_EXTS`) used by the file dialog, drag and drop on the panel and on the Settings window, and the command line
- [x] A `.ns4pbundle` opens as the library and its program loads (`library/bundle_tests.rs`)
- [x] A bundle added to an open `.ns4b` merges its entries
- [x] Spec section 2.3 records the bundle layout with its evidence and limits

## Out of Scope
Decoding programs of other instruments (`.np4p`, `.nw2p`, `.ns3f`) and Sample Library 3 (`.nsmp3`); using the `meta.xml` dependency list.

## Summary of Changes
`file_picker.rs`: `LIBRARY_EXTS`, `is_library_ext`, `is_library_path`; the dialog offers the bundle types. `main.rs` (command line, drop) and `debug_dialog.rs` (Settings drop) use them. Tests in `file_picker.rs`, `main.rs` and the new `library/bundle_tests.rs`. Spec: `docs/specs/cbin-and-presets.md` section 2.3.
