### D152. PUMP clock word: `DM(0xC0230)` is not in the SMP frame, no ARM or SMP writer found in the paths run; span and zero point stay ASSUMED

- **Status:** superseded by [D316](D316-the-pump-master-clock-word-is-a-pno-core-1-accumulator-fed.md) (writer, span and zero point found) and [D353](D353-resolve-oq36-pno-to-fx-master-clock-transfer-via-pno-core-2.md) (transfer to the FX chip)
- **Decided by:** pending the user (task from the parent session; evidence [pump-dsp-source](../research/pump-dsp-source.md))
- **Context:** OQ36 / D149: the PUMP reads `DM(0xC0C70)`, a copy of `DM(0xC0230)`; D149 called it the head of the SMP serial frame and assumed a 32 beat span and a zero at the clock start.
- **Decision:** (1) Record that `0xC0230` lies 4 words before SMP frame A (`0xC0234`), inside the FX strip filled by three 2D receive DMA blocks. (2) Record the negatives: no SMP image store to ring words 4 to 9, no tempo word from the ARM to any DSP in a 30,000 tick A:25 run (not found in the paths run). (3) Keep span and zero point ASSUMED; add two engine tests pinning the native duck rate at 60 / 90 / 126 / 150 BPM and the duck on the clock start. No engine change, no default change, PR #491 untouched.
- **Why:** The writer was not found, so a firmware-derived span does not exist; claiming one would be a guess.
- **Alternatives:** Derive the span from 2.10 Hz (rejected: circular). Flip the default (rejected: open writer, one clip).
- **Impact:** [pump-dsp-source](../research/pump-dsp-source.md), [fx-mod-types](../research/fx-mod-types.md) s7.2, OQ36, ROADMAP 7b, `fx/tests_fw_pump_sync.rs`.
