---
# ns4-mst1
title: Firmware master output path and master compressor as opt-ins
status: completed
type: task
priority: normal
created_at: 2026-12-22T03:00:00Z
updated_at: 2026-12-22T03:00:00Z
---

## Context
The native master bus had an assumed peak compressor and ran the firmware master filter at 1x.

## Higher Goal
The native core matches the firmware where the firmware can answer.

## Acceptance Criteria
- [x] Master filter structure checked against the FX image in `sharc-org`
- [x] `--firmware-master-stage` and `--firmware-master-compressor`, default unchanged and tested
- [x] D1081, research note, spec

## Out of Scope
Absolute level (OQ20), Sub-bus filter, any default change.

## Summary of Changes
`fx/master.rs`, `fx/master_iir.rs`, `render_opts.rs`, `tools/fx_input_path.py interp`, [master-output-interpolator](../docs/research/master-output-interpolator.md).
