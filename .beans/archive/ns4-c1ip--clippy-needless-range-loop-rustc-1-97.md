---
# ns4-c1ip
title: 'Fix clippy needless_range_loop on rustc 1.97.0'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

**Context**: `cargo clippy ... -- -D warnings` fails on rustc 1.97.0 with `clippy::needless_range_loop`.

**Higher Goal**: The workspace passes the CI lint on current stable.

**Acceptance Criteria**
- [x] Clippy passes without `-A` flags.
- [x] No behaviour change; existing tests pass.

**Out of Scope**: Other refactoring, pinning the toolchain.

**Summary of Changes**: Iterator loops in `audio_bus.rs` (`run_tick`), `fw_leslie_tail.rs` (`capture`) and `farfisa_fw/native/mod.rs` (`window_like_machine`).
