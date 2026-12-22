### D1221. SHARC+ MODE1, MODE2 and PCSTK follow the ADSP-21571 simulator
- **Status:** accepted
- **Decided by:** agent (bean ns4-jyvo); the owner reviews the pull request
- **Context:** the model kept every MODE1/MODE2 bit a SHARC+ program wrote and cut a `PCSTK` entry to 24 bits (ASSUMED). The ADSP-21571 simulator does neither ([research](../research/sharc-mode-pcstk.md)).
- **Decision:** on `sharc_plus`, MODE1 keeps `0xF9E7FCFF` and MODE2 `0x003801F9`; a `PCSTK` entry keeps 32 bits and returns use bits 23:0; a `DO` loop entry reads with bit 31 set.
- **Why:** VERIFIED on the vendor simulator; firmware output of 8 images is unchanged over 5,000,000 steps.
- **Alternatives:** follow the ADSP-21573 functional simulator (it differs on the high bits, and the 21571 is cycle accurate); also set bits 27 and 29 on an interrupt entry (rejected: meaning unknown, seen only through the debugger).
- **Impact:** `crates/nord-sharc` sequencer only; `LoopFrame` gains `top_high`.
