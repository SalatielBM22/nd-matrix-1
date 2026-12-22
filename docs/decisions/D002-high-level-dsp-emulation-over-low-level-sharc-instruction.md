### D2. High-Level DSP Emulation over low-level SHARC instruction emulation

- **Status:** accepted 2026-11-10
- **Decided by:** Yuri Olive
- **Context:** Firmware teardown (`Update Nord Stage 4 OS v1.66.exe`) revealed an `ARM0` host image alongside separate SHARC DSP images (`DSPO`, `DSPS`, `DSPF`), without factory mask bootroms or undocumented FPGA/CPLD bus routing.
- **Decision:** Build a High-Level Emulator (HLE) that implements the exact DSP signal topology, parameter curves, and preset formats natively, using static analysis of the firmware and `.ns4b` files as the ground-truth reference.
- **Why:** Emulating three parallel SHARC DSPs + an ARM MCU at the instruction level without bootroms or ASIC schematics is infeasible in real time, whereas native mathematical modeling of B3 tonewheels, ZDF filters, and modal resonators achieves 95%+ sonic parity at a fraction of the CPU load.
- **Alternatives:** Low-level SHARC/ARM instruction emulator (blocked by missing bootrom and custom inter-DSP buses).
- **Impact:** Firmware parser (`firmware.rs`) is used for static inspection and table extraction; audio synthesis runs natively in `nord-core`.
- **Update 2026-11-13:** the engine stays HLE. The SHARC core model in `crates/nord-sharc` is a test oracle for single routines and passes, not a runtime emulator ([D18](D018-rust-sharc-oracle-validated-against-the-adi-cycle-accurate.md)); the original blocker (no boot ROM) does not apply because the oracle loads the images the way the ARM loads them.
- **Update 2026-11-23 (proposed, [D246](D246-lle-is-opt-in-first-the-engine-selection-seam-ships-before.md)):** HLE stays the default engine; an opt-in LLE engine may be added next to it, not instead of it, until Gate 3 evidence says otherwise.
