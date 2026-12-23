---
# ns4-b3np
title: 'B3 processor 0x121E2B as native equations, with an opt-in fast mode'
status: completed
type: task
priority: normal
created_at: 2026-12-22T22:40:00Z
updated_at: 2026-12-22T22:40:00Z
---

## Context
TD-15, ROADMAP 7b.3. After the native generator (ns4-b3gn) the B3 stage still ran its processor on the compiled interpreter.

## Higher Goal
The firmware organ stages run in real time.

## Acceptance Criteria
- [x] The B3 processor runs as hand written equations, bit identical on the whole DM window and both output words (OS v1.66 and v1.68)
- [x] Fast f64 mode behind `--b3-processor-fast on`, off by default
- [x] `ns4 bench --scenario organ-b3-fast` and `organ_fw_bench` measure it
- [x] `render_hash` unchanged

## Out of Scope
Making fast mode the default. The 0.8 ms budget for the exact mode.

## Summary of Changes
`native/b3_proc.rs`, `b3_head.rs`, `b3_mid.rs`, `lane.rs`; the Bass lattice, delay and output sections split so both processors share them; `OrganLayer::set_b3_processor_fast`, `--b3-processor-fast`, bench scenario; spec, research, TECH_DEBT, ROADMAP.
