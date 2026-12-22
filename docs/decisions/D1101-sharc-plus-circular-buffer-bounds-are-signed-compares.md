### D1101. SHARC+ circular-buffer bounds are signed compares

- **Status:** accepted 2026-12-22.
- **Decided by:** task from the repository owner (finish the effect-routine comparison against the ADI simulator).
- **Context:** The multi-tap reverb post-modifies a delay-line index by words such as `0xC0000C56` with circular buffering on. The model compared the stepped index with `B` and `B + L` as unsigned words and did not wrap; the ADSP-21571 simulator wraps by `+L`.
- **Decision:** On a SHARC+ core a positive step wraps when `new >= B + L` and a negative one when `new < B`, both compared as signed 32-bit words. Interpreter and JIT (`dag.rs::dag_next_plus`, `jit.rs::emit_dag_next_ir`). The 214xx rules are unchanged.
- **Why:** The signed rule matches the simulator in 400 of 400 probe cases (post-modify and `MODIFY`, large bases, lengths and steps); the unsigned rule in 218 ([sharc-fx-sim-diff](../research/sharc-fx-sim-diff.md)). The 21489 simulator fits neither rule, so nothing changes there.
- **Alternatives:** exact 33-bit arithmetic (253 of 400), sign of the 32-bit difference (314 of 400).
- **Impact:** `nord-sharc` core, two unit tests. Indices below `0x80000000` are unaffected, so no audio default changes.
