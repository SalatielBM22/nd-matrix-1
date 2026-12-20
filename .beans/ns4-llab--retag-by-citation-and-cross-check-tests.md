---
# ns4-llab
title: 'Retag by citation and cross-check tests'
status: in-progress
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-12-20T22:20:00Z
parent: ns4-lle1
---

## Context
Audit rows A12, A13, A21, A23, A24 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

Evidence for several tags already exists in the repository and is not tied to the code: the comm order FX 0, PNO 1, ORG 2, SY 3, SMP 4 and the pad word for comm 0..2 (`crates/nord-lle/src/engine.rs:28`, `route.rs:3`, `crates/nord-arm/src/machine/boot.rs:22`, `dsp_return.rs:14`, `tools/arm_emu.py:56`; evidence `arm-param-messages.md:32,50`); the SY voice words of the return path (`dsp_return.rs:16-31`) that `runner/live_sy.rs:34-43` already holds as VERIFIED; the `.npno` offsets copied from `tools/arm_smp_flash.py` (`smp_refill.rs:18-29`, checked on 4 files); image names and the "no peripheral model" claim for FX and SY (`load.rs:13,97`); the `2^20` router limit (`route.rs:17`).

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] A test shows each comm's messages land only on words that exist in that image and that comm 4 descriptors pass `SmpRefill`; a documented command logs `comm` at the flow-control routine on an SMP descriptor
- [ ] A test ties the constants of `dsp_return.rs` and `live_sy.rs`; `DM(0x92196)` and `DM(0x9219A)` are read from the SY image after init
- [ ] `parse_strokes` runs over the user's `.npno` files and the stroke counts match each file's directory; a test pins the ring-half toggle of `live_smp.rs:51`
- [ ] An `AccessLog` census per preset backs `load.rs:13,97`; `router.skipped` is 0 after a long run
- [x] No behaviour changes; fmt, clippy, tests and `python tools/check_tests.py` pass
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [x] The row is removed from the audit note, or its target tag is recorded there (`docs/research/lle-assumption-audit.md`)

## Progress 2026-12-20
- Exported `dsp_return::{IDLE_STATES, BUSY_STATES}` (`VERIFIED` by citation, `sy-smp-audio.md` s3) and `{SY_CHIP, VOICES, STATE_BASE, STATE_STRIDE}` (kept `ASSUMED`: no standalone firmware check for comm 3 or `live_sy::{REC_BASE, VOICES}`), with consistency test `crates/nord-lle/tests/assumption_cross_checks.rs::sy_return_constants_match_live_sy_and_engine` (still open: `DM(0x92196)` / `DM(0x9219A)` read from SY after init).
- Verified `smp_refill::{STROKE_TABLE, STROKE_SIZE, CHANNELS_AT, NSTROKES_AT}` on 38/38 `.npno` files (`files=38 max_strokes=2196 total_strokes=20008 grid_aligned=20008 non_monotonic=0 oob=0 bad_ch=0`) via `uv run python tools/check_npno_strokes.py` (`NS4_FACTORY_BACKUP`; synthetic unit tests in `tools/tests/test_check_npno_strokes.py`); recorded in `docs/research/lle-assumption-audit.md`.
- Confirmed `crates/nord-sharc/src/runner/live_smp.rs:119` (`other_half_swaps_the_two_halves`) already pins the ring-half toggle.
- Verification gates: re-run pending commit + `origin/main` merge (see PR #990 comment for exact command output).

## Out of Scope
Any change of engine behaviour.
