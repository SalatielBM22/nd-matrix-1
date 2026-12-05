# B3 Leslie: the lane mixer feeds `0xC013A` through per-record send gains

- **Checked:** 2026-12-05
- **Sources (local, never committed):** `target/PNO/core1_sram.bin` (disassembly `sharc-disasm`, pc `0x121824..`), `sharc-ring --trace`, the LLE engine `lle_golden --scenario pno-key --ticks 6000|9000` with `NS4_LLE_FX_INSTALL=1000,25`, `NS4_LLE_DM_DUMP`, `NS4_LLE_DM_POKE`, `--wav`. Numbers and addresses only.
- **Question:** which of the three inputs missing in [b3-leslie-pump-install](b3-leslie-pump-install.md) (pool slot source, producer of `DM 0xC013A`, ring consumer of the Leslie output) the real firmware path supplies, and what does the Leslie chain do to presence and brilliance when it acts on the lane.

## Findings

| # | Finding | Status |
|---|---|---|
| 1 | The producer of the lanes is the **lane mixer** at pc `0x121824..` (`0x243048` bytes). Each pass it clears `0xC012A/2C`, `0xC013A/3C` (then `0xC0132/34`, `0xC0142/44`), and walks the record ring `PM 0x95104..` (`0x95105` for the second bus). Per record `E`: input pointer `DM(E-32)`, send gains `DM(E-23)`, `DM(E-21)`, `DM(E-19)` and `DM(E-25)`; it adds `input * gain` into the lane pairs at `I5` (`0xC012A`) and `I6` (`0xC013A`) | VERIFIED (disassembly, `sharc-ring` trace: writers `0x12182B/2E`, `0x121880/83`, `0x121933/35`) |
| 2 | The ring members are the six slot records `DM 0xB300F, 0xB301E, 0xB302D, 0xB303C, 0xB304B, 0xB305A` (step 15). `E-32` = lane pointers `0xC010A`, `0xC0112`, `0xC012A`, `0xC013A`, `0xC0132`, `0xC0142`; `E-31/E-29` = 1.3 (dry records) or 1.0; `E-27` = 0.995 (smoothing); `E-25` = 1.0 | VERIFIED (`NS4_LLE_DM_DUMP=pno1:B2FE0:160`, run) |
| 3 | In the LLE run the **send gains `E-23`, `E-21`, `E-19` of every record are 0.0**, so `0xC013A` stays 0 while `0xC012A` and `0xC014A` carry about -8e-4. They are the ARM's words (rotary routing); no ARM write reaches them in the golden run | VERIFIED (run) |
| 4 | Setting `E-21` and `E-19` of the two dry records to 1.0 (`NS4_LLE_DM_POKE=pno1:B2FFA:3f800000:1500,pno1:B2FFC:...,pno1:B3009:...,pno1:B300B:...`, tick 1,500) makes `0xC013A` carry **+4.2e-4** and `0xC014A` drop from -7.9e-4 to -3.7e-4: the Leslie input is the dry lane through the send, and the host output changes (hash `b8079d73...` to `f1c349c5...`, 6,000 ticks) | VERIFIED (run) |
| 5 | The Leslie element (`E = 0xC2F6A`) holds input `0xC013A` at `E-31` and the pointer **`0xC0142` at `E-23`** (output pair, ASSUMED from the field order). Record `0xB305A` reads `0xC0142` with gain 1.0, so the consumer of the Leslie output is the same mixer's second bus; `0xC0142` is still 0.0 at the end of the 6,000 tick run, so the link is not closed | VERIFIED (values), ASSUMED (roles) |
| 6 | Held window (mono mix, RMS over 0.0875..0.2375 s after the first sound, frame 2,038; 9,000 ticks), band share of the total: sends off `sub -26.0, low -0.1, mid -17.9, presence -45.2, brilliance -85.4 dB`; sends on `sub -27.5, low -0.5, mid -18.3, presence -10.0, brilliance -28.5 dB`. RMS -38.4 to -37.5 dB. Presence +36 dB, brilliance +58 dB (both from a near-empty floor) | EMPIRICAL (run; one note, LLE host buffer, no hardware reference) |

## Which input the firmware path supplies

- **Pool slot:** the ARM stage pump (unchanged, ARM side; the free slot source on hardware stays open).
- **Producer of `0xC013A`:** the PNO lane mixer, once the ARM sets the send gains `E-23/E-21/E-19` of the slot records. It is not a DSP routine after the chain and not the ring DMA.
- **Consumer of the output:** the second mixer bus (`0xC0132/0xC0142`, records `0xB304B/0xB305A`); the closure needs the Leslie output pointer at `E-23` to be written by `0x1256AD` (not shown yet).

## Implications

- The gap in [b3-leslie-dark](b3-leslie-dark.md) ("`--leslie firmware` overshoots, presence +4.8, brilliance +5.7") belongs to a path where the send gain is 1.0 for the whole signal; the hardware send value is the missing word. A route in the engine needs those three words per record and the output pointer check before it can be scored.
- No engine route is added in this change: with the sends poked to a guessed 1.0 the result is a feed amount, not a measured firmware value (ASSUMED), and the output side is open.

## Follow-ups

- Trace which ARM routine writes `DM 0xB2FFA/0xB2FFC` (record `E-21/E-19`) on hardware (the Leslie speed and on/off messages).
- Run `0x1256AD` to completion with the send on and check that `0xC0142` becomes non-zero; then score against the hardware clip with `emu_vs_hw.py`.
