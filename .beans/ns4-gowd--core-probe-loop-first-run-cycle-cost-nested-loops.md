---
# ns4-gowd
title: 'Core probe: loop first-run cycle cost, nested loops, other loop-condition flags'
status: completed
type: task
priority: normal
created_at: 2026-11-29T05:42:51Z
updated_at: 2026-11-29T05:42:51Z
parent: ns4-4f1r
---

**Context**: docs/research/sharc-loops.md lists as not measured: the first-run cycle cost of a loop, nested loops, and loop conditions on flags other than AZ/AN. Pattern: gen_*_probe.py, sim_run.py, dxe2fixture.py, *_measured.rs.

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [x] generator (`gen_loopcost_probe.py`), fixtures, measured dumps and test (`loopcost_measured.rs`, 9 tests) for first-run cost, nested loops and the other conditions, on the 21489 and the 21571
- [x] model matches or differences are characterised in docs/research/sharc-loops.md

**Out of Scope**: fixing the jump-first/last loop-body mismatch (bean ns4-cafu, deferred, no firmware use)

## Summary of Changes

* `docs/research/sharc-seq/gen_loopcost_probe.py` (variants `loops`, `nest`, `cond`, `lcenot`, `sfnot`, `--plus`, `--only/--tag`), 450 cases on the 21489 and 387 on the 21571, each run cold and warm.
* Results in `docs/research/sharc-loops.md`: no first-run cost on either simulator (cold == warm everywhere); loop entry costs (`DO UNTIL` +2 / +10, `LCNTR` table on the 21489, +11 for N x B < 12 on the 21571); nested counter loops match the model's pass counts and pay the entry cost per entry; AV/AC and NOT forms match.
* Differences listed and pinned (no firmware use, model unchanged): FLAGn_IN pin default, 21489 `SF` always true (21571 equals the model), arithmetic outer loop around an inner loop (model hangs; 21489 simulator ends), arithmetic inner loop of one instruction inside a counter loop (21489 runs one outer pass fewer), `LCE`/`NOT LCE` as arithmetic conditions.
* Unreachable: loops sharing a last instruction (`cc21k` ea2018), `DO UNTIL NOT SF` on the 21489 (simulator halts), `DO UNTIL LCE` on the 21571 (assembler error), the 21571 `until-lt-outer` nest (simulator did not finish, killed).
* The cycle costs are input for bean ns4-f8ya; the model's timing is not changed.
