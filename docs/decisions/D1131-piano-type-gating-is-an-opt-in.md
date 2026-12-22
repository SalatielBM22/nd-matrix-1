### D1131. Piano feature gating by type is an opt-in

- **Status:** proposed
- **Decided by:** pending owner review
- **Context:** Manual p.25-26 disables String Res on small and electric pianos and Soft Release on Clavinet and Harpsichord. The core applies both to every piano.
- **Decision:** `PianoLayer::type_gating` / `--piano-type-gating` applies the two rules. Default off; not part of `--firmware-all`.
- **Why:** the only source is the manual; no hardware or firmware check.
- **Alternatives:** make it the default (rejected: D22); gate Dyn Comp and EP Soft Release too (rejected: no version source and no time value).
- **Impact:** one more option; default renders are bit-identical.
