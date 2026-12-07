---
# ns4-9mry
title: Pin the plugin DLL so VSTHost cannot run unmapped window code (#629)
status: completed
type: bug
priority: normal
created_at: 2026-12-02T00:08:12Z
updated_at: 2026-12-02T00:26:05Z
---

## Context
Issue #629: 0.1.8 still crashes VSTHost on plugin close (Renoise OK). Registers in the report: RDX=0x1C (WM_ACTIVATEAPP), RIP in no module, reached via MFC _AfxActivationWndProc, which MFC only installs on top-level windows. Our editor child window is already destroyed synchronously (PRs #647, #698), so a top-level window owned by an unloaded DLL (ours or the OpenGL driver loaded through our opengl32 import) is still alive.

## Higher Goal
The VST3 closes cleanly in every Windows host.

## Acceptance Criteria
- [x] The first editor open pins this DLL and opengl32.dll (GET_MODULE_HANDLE_EX_FLAG_PIN)
- [x] Unit test: a pinned module stays mapped after FreeLibrary
- [x] README-VENDORED and a decision record the change
- [x] Checks pass (pytest: 9 Linux/macOS installer tests fail locally on Windows with PermissionError, no Python changed)

## Out of Scope
Patching baseview or the GL driver; reproducing in VSTHost (not installed here).

## Summary of Changes
- `vendor/nih_plug_egui/src/module_pin.rs`: pin by name / by address with GET_MODULE_HANDLE_EX_FLAG_PIN, 5 tests.
- `editor.rs` `spawn` pins this DLL and opengl32.dll once the window is open.
- D277, `docs/specs/daw-plugin.md` Close (Windows) row, README-VENDORED item 7.
- Not reproduced in VSTHost; the reporter is asked to confirm on the next release.
