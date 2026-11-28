---
# ns4-c6kq
title: Follow OS updates automatically
status: in-progress
type: task
created_at: 2026-11-27T12:00:00Z
updated_at: 2026-11-27T12:00:00Z
parent: ns4-lle1
---

## Context
OS v1.68 (2026-11-26) was a recompile of v1.66 ([os-1-68-vs-1-66](docs/research/os-1-68-vs-1-66.md), D257): the DSP images were identical, the ARM side moved. Layout scans (WAVE registry, fonts, DSP image chain) already follow updates; the Rust ARM0 harness (`nord-arm` `Layout`) and the Bass `A` line offsets need one derived table per version.

## Higher Goal
A new Nord OS update works with no code change: the app and tools read the user's own update file and find every address they need.

## Acceptance Criteria
- [x] `Layout` addresses of `nord-arm` found at run time (masked-window anchors, `tools/fw_addr_map.py` masks ported to Rust), `V166` / `V168` kept as tests of the finder (D263)
- [ ] Bass `A` line offsets found by content (the delta names the words, the finder locates them) instead of `dm_text::OS_V168`
- [ ] A check that runs the finder against every update in `.reference/` (v1.44 to the newest) and reports boot / WAVE / font / Bass status per version
- [ ] Release-time note: a new update triggers `tools/fw_addr_map.py` and the check above

## Out of Scope
Porting the 59 Unicorn probe scripts of `tools/arm_*.py` (the six core ones rebind through `tools/arm_layout.py`); SHARC changes (images identical in v1.68).

## Summary of Changes
Partial (criterion 1 done, 2 to 4 open):
- `crates/nord-arm/src/machine/layout/` (`scan`, `anchors` + `anchors.txt`, `discover`, `known`, `mod`): `Layout::resolve` finds the 27 addresses by masked-window hashes; unknown images are refused with the missing fields (`Stop::UnknownImage`); the v1.66 / v1.68 tables are keyed by image hash and cross-checked.
- `arm-layout show|anchors` (`crates/nord-tools`), `tools/arm_layout.py` (same table and hash), `ArmEmu` rebinding for the six core Unicorn scripts.
- Benchmarks take an OS update file (`arm_bench::load_arm_images`).
- Evidence and the v1.66 / v1.68 boot comparison: [arm-layout-discovery](../docs/research/arm-layout-discovery.md).
