### D181. Amp types 8 and 9 (LP24 / HP24) are one state variable pair `0x124EFA`; model and recorded oracle cases, no Rust port yet

- **Status:** accepted 2026-11-21
- **Decided by:** the DSP-image hunt session (research record; no behaviour change), reported to the coordinating session.
- **Context:** [fx-type-map](../research/fx-type-map.md) s10 left amp types 7..9 open (module and organ unit instance unknown); OQ31 listed LP+HP and the Clav EQ as unmodelled.
- **Decision:** (1) Record in [amp-types-789](../research/amp-types-789.md) that types 8 and 9 install one routine (`0x124EFA` core 1, `0x124586` core 2) whose mode word picks LP or HP, with oracle-verified equations (`tools/fx_model_lp24.py`, worst error 4.7e-07). (2) The organ unit instance of the tone stack `0x1243F4` is PNO core 1 `0x125261`. (3) Clav EQ is a documented negative result. (4) No Rust port until the unit template constants and the word tables are captured.
- **Why:** A port with `ASSUMED` template constants would only prove the formula against itself (`.agents/rules/provenance-in-code.md`).
- **Alternatives:** Port now with assumed constants (rejected: no hardware evidence). Skip the record (rejected: the routine identity and equations are reusable).
- **Impact:** `tools/fx_model_lp24.py`, `tools/tests/test_fx_model_lp24.py`, `docs/research/data/fx-lp24-oracle-cases.json`, `docs/research/amp-types-789.md`; OQ31 and fx-type-map s10 updated. No engine change.
