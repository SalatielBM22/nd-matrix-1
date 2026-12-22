### D1095. SIMD bit operations and USTAT loads also act on the complement system register

- **Status:** accepted 2026-12-22.
- **Decided by:** task from the repository owner (check the effect routines against the ADI simulator).
- **Context:** The amp cabinet routine differed from the ADSP-21571 simulator in `ASTATy` bit 18 (PEy's `BTF`) in 9 of 24 cases. The model applied `BIT` operations to the named system register only and set `BTF` for PEx only.
- **Decision:** In SIMD mode, for `USTAT1/2`, `USTAT3/4`, `ASTATx/y` and `STKYx/y`: `BIT SET/CLR/TGL` apply to the pair; `BIT TST/XOR` give PEy's `BTF` the test of the complement register (of the register itself when it has none); an immediate load of a `USTAT` register writes both. The interpreter, micro-op and AOT paths share it (`moves.rs::sreg_complement`, `simd_load_twin`).
- **Why:** Measured on the ADSP-21571 simulator, 328 bit-operation cases, 0 differences after the change ([sharc-fx-sim-diff](../research/sharc-fx-sim-diff.md)). The `STKYy` to `STKYx` direction follows from the pairing and was not measured.
- **Alternatives:** change only `BTF` (rejected: the register writes differ too).
- **Impact:** `nord-sharc` core, three unit tests. `ASTATy` / `STKYy` immediate loads, `USTAT` register moves and memory loads in SIMD stay unmeasured. No audio default changes.
