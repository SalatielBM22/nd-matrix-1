---
# ns4-wq9u
title: 'Bug: ns4 debug build overflows main-thread stack in render-patch (reverb buffers)'
status: completed
type: bug
priority: normal
created_at: 2026-11-12T01:57:08Z
updated_at: 2026-12-22T19:06:38Z
parent: ns4-trkb
---

## Context
`target/debug/ns4.exe render-patch` aborts with 'main has overflowed its stack' (Box::new of large arrays such as fdn_bufs [[f32;8192];4] is built on the stack in debug). Release works.

## Acceptance Criteria
- [x] Construct large FX buffers on the heap without a stack temporary (vec![..].into_boxed_slice() or boxed_array helper)
- [x] Test constructing 7 LayerFxChain in a thread with a small stack

## Out of Scope
Audio changes.

## Summary of Changes
Reconciled 2026-12-22 against origin/main: Large FX buffers are now allocated directly on the heap (crates/nord-core/src/heap_array.rs) and the seven chains are built one element at a time. engine_lifecycle_runs_on_a_small_stack constructs the engine on a 256 KiB stack (crates/nord-core/src/engine/tests_footprint.rs).
