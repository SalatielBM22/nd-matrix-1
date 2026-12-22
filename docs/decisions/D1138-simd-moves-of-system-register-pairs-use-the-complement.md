### D1138. SIMD moves of system-register pairs use the complement on PEy

- **Status:** accepted 2026-12-22.
- **Decided by:** task from the repository owner (work the effect-routine follow-ups).
- **Context:** D1095 left four SIMD forms unmeasured. A differential probe found the model wrong for `USTAT` moves and loads, and for immediates, moves and stores naming `ASTATy` or `STKYy`.
- **Decision:** In SIMD mode every immediate, register, load and store access to `USTAT1`/`2`, `USTAT3`/`4`, `ASTATx`/`y` or `STKYx`/`y` uses the named register on PEx and its complement on PEy. A source that is neither a data register nor a paired one is broadcast. On SHARC+ a move within the `STKY` pair writes the named register first and the complement takes its value. Both the 21489 and SHARC+ profiles.
- **Why:** `simd_sysreg_probe.py`: 294 of 294 cases match on the ADSP-21571 and on the ADSP-21489 simulator ([sharc-fx-sim-diff](../research/sharc-fx-sim-diff.md)).
- **Alternatives:** complement only for the X-named forms (the model before: 143 of 270 cases differed on the 21571).
- **Impact:** `nord-sharc` moves and loads, unit tests. Extends D1095.
