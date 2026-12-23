---
# ns4-edg1
title: 'Piano sample stream: edge handling and the step limit'
status: completed
type: task
priority: normal
created_at: 2026-12-23T01:45:00Z
updated_at: 2026-12-23T02:00:00Z
parent: ns4-lle1
---

## Context
ROADMAP 7b.5 kept "Edge handling of the sample stream and the step limit of one decoded sample per frame" open. Loop wrap and in-loop decay were already done (D255).

## Higher Goal
Make the native core match the firmware on every factory program, with the LLE as oracle (epic `ns4-lle1`).

## Acceptance Criteria
- [x] What is still different at the stream edges is listed and checked against the voice model ([piano-stream-edges](../../docs/research/piano-stream-edges.md)).
- [x] The step limit is measured against every factory key map (`piano_stream_census`).
- [x] Opt-in switch for the edge difference, default renders unchanged, guard numbers recorded.
- [x] Spec, decision, ROADMAP and tests.

## Out of Scope
Default audio changes, level, synth, FX, cabinets.

## Summary of Changes
`piano/stream_edge.rs`, `--piano-stream-edges` (opt-in), `piano_stream_census`, research note and spec. No step clamp: no factory key can exceed the limit unbent or with the stick up.
