### D344. Record verified OQ21 biquad/gain table layout and OQ36 v1.68 bindings / negative PNO descriptor scan

- **Status:** accepted (renumber on merge; `D341` highest on `origin/main`, `D342` and `D343` in open PRs #980 and #982 on 2026-12-20).
- **Decided by:** documentation verification task (`agy/oq21-oq36-docs`). No engine or default behavior changes.
- **Context:** A research report hypothesized exact layouts, literal-pool references, v1.68 offsets, and static PNO scan results for OQ21 (FX type pairs, biquad table `0x2F730C`, stage gain table `0x2AE5B4`) and OQ36 (`DM(0xB016E)` tempo word, PNO accumulator `0x242368`, and `DM(0xB03F9) -> DM(0xC0230)`).
- **Decision:** Independently reproduce and record only the verified facts in [oq21-oq36-verification](../research/oq21-oq36-verification.md), narrow OQ21 and OQ36 in [OPEN-QUESTIONS](../OPEN-QUESTIONS.md), update [fx-eq-words](../research/fx-eq-words.md) s5, [pump-clock-writer](../research/pump-clock-writer.md), and [effects-and-routing](../specs/effects-and-routing.md), and ship the tested checker `tools/oq21_oq36_check.py`. Keep every unverified item (including the PNO→FX transfer to `DM(0xC0230)`, the consumer of `0xC01BE108` / `[r0+0x1C8]`, and the consumer of `0x2AE5B4`) open.
- **Why:** Prevents unverified hypotheses from entering specs while preserving reproducible checks against local firmware images without committing firmware bytes or disassembly (D20, D128).
- **Alternatives:** Leave the findings only outside the repo (rejected: hard to reproduce and audit); close OQ21/OQ36 completely (rejected: the consumers and the PNO→FX transport link remain unfound).
- **Impact:** Docs and `tools/oq21_oq36_check.py` (+ `tools/tests/test_oq21_oq36_check.py`) only. No Rust changes; `render_hash` unchanged.
