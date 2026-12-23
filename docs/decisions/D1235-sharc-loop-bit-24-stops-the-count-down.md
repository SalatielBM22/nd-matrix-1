### D1235. SHARC+: PCSTK bit 24 keeps a loop from counting down

- **Status:** accepted 2026-12-22.
- **Decided by:** task from the repository owner (close the open items of the `PCSTK` measurement).
- **Context:** The model ended a `DO` loop whose top-of-loop entry was rewritten with bits 30:24 set. The ADSP-21571 simulator did not end it for high bytes `0x01` and `0xFF`.
- **Decision:** On a SHARC+ core, while bit 24 (`ISCALL`) of the entry is set, the loop end branches back to the top and `CURLCNTR` does not count down. Bits 25..31 have no effect.
- **Why:** One bit at a time on the simulator (`pcstk_step_probe.py`, groups `loop-*`): only bit 24 keeps the loop, with `CURLCNTR` held at 2.
- **Alternatives:** leave it unmodelled, as no image writes the bit.
- **Impact:** `nord-sharc` `finish_step`; one unit test. No image writes the bit, so no render changes. Bit 24 with `CURLCNTR` = 1 is not measured; the model keeps looping.
