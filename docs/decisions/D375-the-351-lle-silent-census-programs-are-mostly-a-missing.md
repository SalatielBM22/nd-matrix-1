### D375. The 351 LLE-silent census programs are mostly a missing harness tap, not an LLE hole; `lle_golden` gets no default tap here
- **Status:** proposed (renumber on merge; D375 was free on 2026-12-21).
- **Decided by:** Claude, per D22; no default change.
- **Context:** the census (#1003) left 351 of 384 programs silent in the plain LLE with a lane-level cause guess.
- **Decision:** classify every silent program ([lle-silent-programs](../research/lle-silent-programs.md), `tools/lle_silent_causes.py`, `docs/research/data/lle-silent-causes.csv`). Record the groups by primary cause: audible with the synth tap that `lle_golden` lacks 187 (some also lack another lane; the tap is a unity-gain stand-in, not parity numbers), piano 93, sample layer B or C 41, wrong scenario 28, `synth` (silent even with the tap and master clock) 2. Do not wire the tap into `lle_golden` here; the LLE synth session (ns4-y6wg) owns it.
- **Why:** `lle_engine_run --synth-tap --keep-boot-ports` makes 181 of 189 synth-layer programs audible and `--master-clock` 6 more; every program has a layer that sounds at note 60, so no test-event cause exists.
- **Alternatives:** add `NS4_LLE_SYNTH_TAP` to `lle_golden` now (rejected: the session on the synth lane owns it, and the tap is an ASSUMED stand-in); keep the lane-level cause strings (rejected: they put 107 sample programs under "no stage reaches the tap").
- **Impact:** one tool, tests, a data file and a note; OQ70 gets the tap result; no audio, golden digest or default changes.
