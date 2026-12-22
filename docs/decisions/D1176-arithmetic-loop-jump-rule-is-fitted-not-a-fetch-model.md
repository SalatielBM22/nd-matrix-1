### D1176. A jump first or late in an arithmetic loop follows a fitted rule, not a fetch-level model

- **Status:** accepted.
- **Decided by:** research task.
- **Context:** 126 of 440 simulator cases differed for a jump to the next instruction as the first or second to last body instruction of a `DO ... UNTIL cond` loop (bean `ns4-cafu`). The bean expected that a fix needs a fetch-level loop model. No simulator was available for new probes.
- **Decision:** `core/arith_jump.rs` ends the loop early for exactly the measured shape when the condition holds: at once, skipping the instruction after the loop, for the first position; after the last body instruction for the second to last.
- **Why:** It reproduces all 440 `branch` and 60 `trace` cases, sits in the loop step every engine already uses for arithmetic loops, and no firmware loop is known to need more.
- **Alternatives:** A fetch and pipeline model of the sequencer (rejected: a large change to every engine with no further data to check it against). Leave the difference pinned (rejected: the measured cases can be matched cheaply).
- **Impact:** Unprobed branch shapes behave as before. ASSUMED: at the second to last position the last instruction still runs. [sharc-loops](../research/sharc-loops.md) has the rule and the probe that would settle it.
