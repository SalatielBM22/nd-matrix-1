### D1098. A multi-tap reverb that was never fed counts silent calls and applies them in closed form

- **Status:** proposed 2026-12-22
- **Decided by:** pending (owner).
- **Context:** Issues #691 and #654: every layer chain runs each frame, also for layers that never sounded. The task was to skip silent chains without changing any output bit.
- **Decision:** `ReverbMulti` counts the silent calls made while its delay line has never held a sample, and applies them in closed form before the next signal, amount or colour change. It is on by default and has no switch. A fed chain is never skipped.
- **Why:** The output and the whole machine state equal the always-run path (tests over every type and colour), and the reverb is about 70 % of a silent chain. A fed chain ends in a residue around `1e-36` that never reaches zero, so no bit exact skip exists for it ([fx-idle-skip](../research/fx-idle-skip.md)).
- **Alternatives:** The `--fx-idle-skip` threshold of D161 (not bit identical, stays opt-in); flush the residue to zero so that tails end (changes output bits); skip the whole chain (needs every stage's clocks advanced; only the reverb is large enough to start with).
- **Impact:** `fx/fw_rvbm_idle.rs`, `fx/fw_rvbm.rs`, [effects-and-routing](../specs/effects-and-routing.md). `idle` mean 1.76 to 0.87 ms per block, `typical` 1.64 to 1.13; scenarios with all chains fed are unchanged.
