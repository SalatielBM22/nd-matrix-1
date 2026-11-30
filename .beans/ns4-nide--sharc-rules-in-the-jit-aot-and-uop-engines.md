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

A refusing or falling-back guard in the engines was judged too invasive for the follow-up PR: `census_engines.rs`, `census.rs` and `sharc_jit_diff` run the engines on plus cores to compare them with the interpreter, and a fallback would make that comparison vacuous.

**Higher Goal**: Every execution engine matches the SHARC+ simulator on the cores that run SHARC+ (OQ37).

**Acceptance Criteria**
- [ ] size first with the site counts of the sibling bean (do firmware sites run these behaviours?)
- [ ] either port the five rules to the engines, or fall back to the interpreter in `run_jit` / `run_aot` / `run_uop` when `sharc_plus` is set (a test per engine, and a bypass for the engine comparison tools)
- [ ] the lockstep compare covers a program that hits each of the five behaviours

**Out of Scope**: new probes on the CCES simulator.

**Summary of Changes**: (open)
