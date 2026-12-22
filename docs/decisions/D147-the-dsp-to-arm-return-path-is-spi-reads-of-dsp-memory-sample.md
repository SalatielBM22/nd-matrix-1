### D147. The DSP to ARM return path is SPI reads of DSP memory; sample ring refill is not an ARM signal; an opt-in return source answers them

- **Status:** proposed 2026-11-17
- **Decided by:** pending the user (task from the parent session; evidence [dsp-to-arm-return](../research/dsp-to-arm-return.md))
- **Context:** D138 left the DSP to ARM direction as telemetry; D143 left the SPI1 device behind `0xC00119A4` open.
- **Decision:** (1) The ARM reads DSP state only through SPI reads of DSP data memory (`0xC00119A4`, `0xC00117E8`, `0xC0066E64`); SPI1 is the DSP SPI slave. In a note it reads the SY idle voice mask `DM(0x92196)` and 3 peeks of `DM(0xC1DDC..F)` (PNO core 2, ORG cores 1, 2). (2) Add the opt-in `tools/arm_dsp_return.py` return source and `arm_dsp_live.py --return-path`; nothing changes unless used. (3) Sample ring refill is not an ARM signal. (4) For 2 SAMPLE programs run in three modes the SY words, voice updates and key-down delay equal the neutral stub; voice free timing needs a live SY chip.
- **Why:** The reads are the only DSP to ARM data path found; the answers from images and shadow reproduce the D143 neutral read.
- **Alternatives:** Invent a ring refill reply (rejected: no ARM reader exists); model the release transition in Python (rejected: it is a DSP sample position test).
- **Impact:** `tools/arm_dsp_return.py`, `tools/arm_dsp_return_run.py`, `tools/arm_dsp_live.py`, research note, ROADMAP, emulation-coverage, audio-remaining row 2, OQ22; no render change.
