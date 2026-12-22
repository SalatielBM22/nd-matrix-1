### D17. Chip identity: FX, PNO and ORG run on ADSP-2157x (SHARC+), SY1SY2 and SMP on ADSP-2148x

- **Status:** accepted 2026-11-12
- **Decided by:** Yuri Olive (accepted by merging PR #63; evidence in [sharc-chip-identity](../research/sharc-chip-identity.md))
- **Context:** The oracle assumed ADSP-21489 for all five DSP images. The FX, PNO and ORG images address `0x31xxxxxx` registers and `0x28xxxxxx` core aliases that the 2148x map does not have.
- **Decision:** Model FX, PNO and ORG (two cores each) as **ADSP-2157x** (SC57x family, dual SHARC+; most likely ADSP-21571; the A5 core is unused) and SY1SY2 and SMP as **ADSP-2148x** (most likely ADSP-21489). The ARM host is the TI AM1705. SHARC+ differences (system-register write masks, DO encoding, L2 at `0x20000000`, SEC0, SPI2 peek port, descriptor DMA, TRU) are modelled in `core/periph/` and selected per image (`--sc57x`, `Core::sharc_plus`).
- **Why:** Register census: every `0x2xxxxxxx..0x3xxxxxxx` immediate in the three images maps into one CCES `ADSP_21571_device.h` block (VERIFIED). SY1SY2 and SMP start with the 2148x SPI-slave boot kernel (HWR table 24-10), and the Nord Piano 4 board photo shows two ADSP-21489. The family is **high** confidence, the exact 2157x part (21571 vs 21573) **medium**.
- **Alternatives:** Keep ADSP-21489 for everything (wrong peripheral map, the ORG init never completes); model SC58x (ruled out by TRU numbers and SPU/RCU placement).
- **Impact:** `crates/nord-sharc/src/core/periph/`, per-chip flag masks ([sharc-plus](../research/sharc-plus.md)), two simulator targets in `sim_batch.py` (21489, 21571). Open: probes P1..P8 ([ROADMAP](../ROADMAP.md) 7b.1) and the exact 2157x part (OQ in [OPEN-QUESTIONS](../OPEN-QUESTIONS.md)).
