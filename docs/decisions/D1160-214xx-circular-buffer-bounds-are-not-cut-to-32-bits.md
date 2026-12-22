### D1160. 214xx circular-buffer bounds are not cut to 32 bits

- **Status:** accepted 2026-12-22.
- **Decided by:** repository owner (asked to investigate the rule left open in `ns4-xawx`).
- **Context:** The model compared the stepped index with `B` and `B + L` as unsigned 32-bit words. The ADSP-21489 simulator matched that in 338 of 400 probe cases.
- **Decision:** On a 214xx core a step `M >= 0` wraps when the 32-bit sum is `>= B + L`, with `B + L` not cut to 32 bits. A step `M < 0` wraps when the true (possibly negative) sum is `< B`; if the sum plus `L` is still negative the index is `0xFFFFFFFF`. Interpreter and JIT (`dag.rs::dag_next`, `jit.rs::emit_dag_next_ir`). SHARC+ (D1110) is unchanged.
- **Why:** 800 of 800 random cases and 595 of 600 boundary cases on the simulator ([sharc-fx-sim-diff](../research/sharc-fx-sim-diff.md)).
- **Alternatives:** unsigned (338 of 400 on seed 5), signed (220), sign of the 32-bit difference (276), exact arithmetic (332).
- **Impact:** `nord-sharc` 214xx paths only. Buffers with `|M| <= L <= B` at internal-memory addresses behave as before. The 5 boundary misses have `L > 0x80000000` and a positive step and are not modelled.
