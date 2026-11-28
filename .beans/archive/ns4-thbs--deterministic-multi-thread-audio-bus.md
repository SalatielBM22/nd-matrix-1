---
# ns4-thbs
title: 'Deterministic multi-thread audio bus scheduler'
status: completed
type: task
priority: normal
created_at: 2026-11-28T09:00:00Z
updated_at: 2026-11-28T20:00:00Z
parent: ns4-lle1
---

## Context
Even when each SHARC core meets the 46.08 us pass budget, the total work of all cores is several budget periods (`docs/research/sharc-lle-realtime.md`), so real time needs the cores spread over host threads. `pass_sched` threads the passes but exchanges no frames; the audio bus (`runner/audio_bus*.rs`) exchanges frames between chips on one thread. `ns4-lle4` lists "frame exchange inside the threaded scheduler" as not done.

## Higher Goal
Run ARM0 and the eight SHARC cores on host threads with an exact, deterministic frame exchange (`ns4-lle1`), so the speedup of the threaded engine can be measured and the faster-core work lands on a working scheduler.

## Acceptance Criteria
- [x] Design note `docs/research/threaded-bus.md`: placement, hop granularity, barrier points, equality argument
- [x] `runner/threaded_bus/`: per-chip worker threads, pre-allocated SPSC frame rings, an epoch per tick, no lock and no allocation per tick, stop and flush path, a worker panic is an error not a hang
- [x] Tests: threaded host buffer and digest identical to `AudioBus::run_tick` for 1..N threads with random jitter on synthetic ORG/PNO/SY/SMP/FX graphs with a feedback loop and on real `CoreNode`s; panic, error, stop and shutdown tests; two mutations of the exchange are caught
- [x] Per-thread busy and wait telemetry (`RunTelemetry`), outside the digest
- [x] Spec subsection in `docs/specs/lle-engine.md`, ROADMAP line
- [x] CI green on the PR (PR 715, merged)
- [x] Review follow-up (PR 715 review): `push_input`/`queued` between runs and after a stop equal `AudioBus` (drain of the last tick), committed mutation tests, provenance tags, current floor numbers

## Out of Scope
Wiring `ThreadedBus` into `LleEngine` / `lle_system::build_node` (`Send` nodes, lle4-audio and lle-wire lanes); a measured speedup on real images (needs the local images); `BusNode::run_pass_into`; persistent threads and a host output ring for live use; faster cores.

## Summary of Changes
- `runner/threaded_bus/{mod,config,plan,run,worker,exchange,ring,fifo,sync,telemetry,digest}.rs` plus test fixtures and tests `synth.rs`, `tests.rs`, `tests_faults.rs`, `tests_between_runs.rs`, `tests_mutants.rs`; `runner/mod.rs` gains one `pub mod` line. Additive: `audio_bus*`, `lle_system`, `pass_sched` are unchanged.
- Docs: `docs/research/threaded-bus.md`, "Threaded audio bus" subsection of `docs/specs/lle-engine.md`, one ROADMAP line.
- Review follow-up: the last tick of a run is routed into the node FIFOs when the run ends (finding B1), the two mutations are tests (`plan::Mutation`, test builds only), `slot_frames` and the FNV constants carry a `VERIFIED` tag with a test, the synthetic coefficients are tagged `ASSUMED`, the floor numbers follow `sharc-lle-realtime.md` (x3.5 ORG Core2, ASSUMED to carry over).
- Open (design note follow-ups): `Send` nodes in `lle_system`, a measured speedup on real images, `BusNode::run_pass_into`, persistent threads and a host ring for live use, tests for the coordinator abort path.
