---
# ns4-nide
title: SHARC+ rules in the JIT, AOT and uop engines
status: todo
type: task
created_at: 2026-11-30T21:05:18Z
updated_at: 2026-11-30T21:05:18Z
parent: ns4-4f1r
---

**Context**: PR #766 fixed five SHARC+ behaviours in the interpreter only (`dualmove.rs` flags, `float_mul.rs` `mul_plus`, `dag_modes.rs` CB7S/CB15S with L = 0 and `modify_to`, `moves.rs` ASTAT/STKY loads, `shifter` 12-bit counts and bit 22), gated on `Core::sharc_plus`, which `enable_sc57x` sets for FX, PNO and ORG. `run_jit`, `run_aot` and `run_uop` still use the 21489 rules, and `sharc_run` uses `run_auto` (JIT) on those cores. The uop lockstep compare (`uop/verify/compare`) skips `sharc_plus` as a config field and passes only because no covered program hits these behaviours.

Guard (done in PR #774): `run_jit`, `run_jit_profiled`, `run_aot` and `run_uop` run the interpreter when `sharc_plus` is set, with one test per engine. `census_engines.rs`, `census.rs` and `sharc_jit_diff` replay 21489-only cases, so they are unaffected. What the guard touches: the uop lockstep compare Periph row (`uop/verify/compare/periph.rs`, `rows.rs`), the `uop/exec/**/tests_*.rs` that call `enable_sc57x` (they still pass, now on the interpreter path), and `sharc_run` (`bin/sharc_run.rs`, `run_auto`), whose SHARC+ cores no longer get JIT speed.

**Higher Goal**: Every execution engine matches the SHARC+ simulator on the cores that run SHARC+ (OQ37).

**Acceptance Criteria**
- [ ] size first with the site counts of the sibling bean (do firmware sites run these behaviours?)
- [x] fall back to the interpreter in `run_jit` / `run_aot` / `run_uop` when `sharc_plus` is set (a test per engine)
- [ ] port the five rules to the engines, then drop the guard (the SHARC+ cores of `sharc_run` run at interpreter speed until then; measure the cost)
- [ ] the lockstep compare covers a program that hits each of the five behaviours

**Out of Scope**: new probes on the CCES simulator.

**Summary of Changes**: (open)
