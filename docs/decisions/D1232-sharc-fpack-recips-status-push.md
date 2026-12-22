### D1232. SHARC `FPACK` rounding, `RECIPS` underflow and the SHARC+ interrupt status push follow the simulators
- **Status:** accepted
- **Decided by:** the simulator measurements (bean `ns4-llaa`).
- **Context:** Audit rows A14 and A15 listed `ASSUMED` SHARC forms. A reach scan and edge cases on the ADSP-21489 and ADSP-21571 simulators found three differences on forms the model implements ([sharc-assumed-forms](../research/sharc-assumed-forms.md)).
- **Decision:** `FPACK` rounds ties up. `RECIPS` of a finite input above `2^126` sets STKY `AUS`. On SHARC+, `SFT0I`..`SFT3I` entry pushes the status stack, like the two timer vectors (`SFT1I`, `SFT2I` inferred from their family); so does `SECI` (measured on the ADSP-21573 functional simulator only).
- **Why:** The simulators are the reference for instruction semantics; ties-to-even was a textbook guess.
- **Alternatives:** Keep the old rules and record the differences. Push the status stack on every SHARC+ vector: rejected, the other vectors are not measured (they do not latch from software).
- **Impact:** `FPACK` is reached by FX, ORG and PNO, so their 16-bit stores can differ by one code on ties. The 8 firmware image cores give identical output over 5M steps each.
