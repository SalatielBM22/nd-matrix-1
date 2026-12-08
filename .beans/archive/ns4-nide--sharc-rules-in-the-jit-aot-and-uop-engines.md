---
# ns4-nide
title: SHARC+ rules in the JIT, AOT and uop engines
status: completed
type: task
created_at: 2026-11-30T21:05:18Z
updated_at: 2026-12-05T12:00:00Z
parent: ns4-4f1r
---

**Context**: PR #766 fixed five SHARC+ behaviours in the interpreter only (`dualmove.rs` flags, `float_mul.rs` `mul_plus`, `dag_modes.rs` CB7S/CB15S with L = 0 and `modify_to`, `moves.rs` ASTAT/STKY loads, `shifter` 12-bit counts and bit 22), gated on `Core::sharc_plus`, which `enable_sc57x` sets for FX, PNO and ORG. `run_jit`, `run_aot` and `run_uop` still use the 21489 rules, and `sharc_run` uses `run_auto` (JIT) on those cores. The uop lockstep compare (`uop/verify/compare`) skips `sharc_plus` as a config field and passes only because no covered program hits these behaviours.

Guard (done in PR #774): `run_jit`, `run_jit_profiled`, `run_aot` and `run_uop` run the interpreter when `sharc_plus` is set, with one test per engine. `census_engines.rs`, `census.rs` and `sharc_jit_diff` replay 21489-only cases, so they are unaffected. What the guard touches: the uop lockstep compare Periph row (`uop/verify/compare/periph.rs`, `rows.rs`), the `uop/exec/**/tests_*.rs` that call `enable_sc57x` (they still pass, now on the interpreter path), and `sharc_run` (`bin/sharc_run.rs`, `run_auto`), whose SHARC+ cores no longer get JIT speed.

**Higher Goal**: Every execution engine matches the SHARC+ simulator on the cores that run SHARC+ (OQ37).

**Acceptance Criteria**
- [x] size first: the census replay on every engine found 147 of 1,134 cases differing on the uop engine (NaN products, 12-bit/bit-22 shift immediates, MODIFY into I7/I15)
- [x] fall back to the interpreter in `run_jit` / `run_aot` / `run_uop` when `sharc_plus` is set (a test per engine)
- [x] port the rules to the engines, drop the guard; measured: uop with probe ranges about 3x faster than the interpreter on PNO 2 and ORG 2 images, rules cost inside noise
- [x] a replay of all 1,134 SHARC+ cases on interpreter, JIT, uop, native uop and AOT shifts, plus a 33-deep CALL / 40 RTS overflow program per tier; `lle_golden --sharc-tier uop-checked` on all six SHARC+ DSP cores (PNO 1/2, ORG 1/2, FX 1/2)

**Out of Scope**: new probes on the CCES simulator.

**Summary of Changes**
- Guards removed from `run_jit`, `run_jit_profiled`, `run_aot`, `run_uop` (cycle costs stay interpreter-only); guard tests flipped.
- `float_mul::plus_fix` (NaN products) in uop `Elem::mul/mul2`, AOT `aot_fmul`, `Pe::k_mul`, `aot_pair_exec`.
- Shift-immediate words with a 12-bit count or bit 22 stay interpreter steps in the uop and AOT lowerings (`shifter::shift_imm_plus_differs`).
- MODIFY into I7/I15 flags the destination (uop `modify`, `modify_imm`, `UF_CB`; AOT `regform`).
- New `census_plus_engines.rs`; `Engine::UopNative` in the census; `lle_golden --sharc-tier ... --times`; `SharcTier::UopChecked`; `lle_sharc_bench` boots SHARC+ cores for pno/org/fx.
- Honest notes: the overflow tests passed before the change (the flow handlers share `push_return`); the golden scenarios do not discriminate (same result with the fixes off); the uop tier in the golden harness is 20 to 60 times slower than the interpreter because of default extent ranges (follow-up).
