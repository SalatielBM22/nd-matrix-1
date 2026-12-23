---
# ns4-a64v
title: VST3 as an optional feature so Linux aarch64 builds
status: completed
type: bug
priority: normal
created_at: 2026-12-22T19:30:00Z
updated_at: 2026-12-22T20:00:00Z
---

## Context

`nord-plugin` does not compile for `aarch64-unknown-linux-gnu` (Raspberry Pi): at nih-plug rev `95034d55` the VST3 wrapper casts to `i8`, while the `vst3` 0.3.0 types are `c_char` (`u8` there). Reproduced by cross `cargo check`: 12 `E0308` errors in `src/wrapper/vst3/`.

## Higher Goal

Run the standalone and CLAP plugin on a Raspberry Pi.

## Acceptance Criteria

- [x] `vst3` is a default feature of `nord-plugin`; `--no-default-features` removes it from the tree
- [x] aarch64 check fails before and passes after with `--no-default-features`
- [x] Default build, plugin IDs and `param-ids.snapshot` unchanged
- [x] Build documented; spec and D233 updated

## Out of Scope

Fixing the casts in nih-plug; running on Pi hardware; an arm64 CI job or release artifact.

## Summary of Changes

`[features]` in `crates/nord-plugin/Cargo.toml`; VST3 impl, export and class ID assertions gated; `tools/tests/test_plugin_features.py`; docs.
