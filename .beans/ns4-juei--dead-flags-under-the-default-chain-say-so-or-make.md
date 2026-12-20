---
# ns4-juei
title: 'Dead flags under the default chain: say so or make them act'
status: completed
type: task
priority: low
created_at: 2026-12-18T22:05:15Z
updated_at: 2026-12-18T22:05:31Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s3.1: --filter-engine firmware (synth/render.rs:601: strip chain already uses the firmware filter), --organ-level firmware, --synth-res-smooth, --farfisa-processor move 0 (--b3-tail on equals the default: the constructor starts with the tail on; the ablation is --b3-tail off) of 384 programs.

**Higher Goal**: flags and GUI labels that do what they say.

**Acceptance Criteria**
- [x] Cause per flag recorded (OS image needed, redundant under strip chain, other)
- [x] `render-patch` usage line and GUI info text say when a flag has no effect
- [x] Unit test per flag that its effect is nil or non-nil as documented
- [x] --b3-tail help text distinguishes on (default) from off

**Out of Scope**: changing defaults.

## Summary of Changes

- Causes: `--filter-engine firmware` redundant under the strip chain; `--organ-level firmware` is already the model default for Pipe, Vox and B3 (new test); `--synth-res-smooth` default on since D327 (existing test); `--farfisa-processor on` needs the OS update file (existing fallback test). GUI info texts and the `render-patch` usage line say so; `--b3-tail` text says on is the default and off the ablation (D343).
