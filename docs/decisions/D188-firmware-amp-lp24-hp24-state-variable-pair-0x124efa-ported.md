### D188. Firmware Amp LP24 / HP24 (state variable pair `0x124EFA`) ported, opt-in `--firmware-fx-ports lp24`

- **Status:** accepted 2026-11-21
- **Decided by:** the DSP-image hunt session (opt-in port, default unchanged), reported to the coordinating session.
- **Context:** D181 identified the routine and equations; this adds the unit template constants and the full word tables and ports it.
- **Decision:** `FirmwareFx::lp24` (`--firmware-fx-ports lp24`) runs `fx/fw_lp24.rs` for `AmpCabinet::LpFilter` / `HpFilter` instead of the engine's two biquad pairs. Opt-in: not in `ALL`, `PARITY` or `PORT_NAMES`. Latency 4 frames on that layer.
- **Why:** Equations, template constants and all `kAmpMidFreq` / `kAmpMid` words are VERIFIED against the oracle and the ARM capture; no hardware clip of an LP24 / HP24 program exists to justify a default flip (D22).
- **Alternatives:** Put it in `ALL` / `PARITY` (rejected: no clip evidence, and `PORT_NAMES` is mirrored by the GUI and tests). Keep the biquad stand-in only (rejected: wrong damping, clipping and smoothing).
- **Open:** the cutoff unit (rate scale at 48 kHz), the mapping of the engine Mid Freq to a table index, the Mid knob to counts mapping (ASSUMED), type 9 words assumed equal to type 8's (the filter list `0xC044398C` is shared, `fx-param-fits.csv`).
- **Impact:** `fx/fw_lp24.rs`, `fx/fw_lp24_tables.rs`, `fx/amp_eq.rs`, `fx/firmware_fx.rs`, `fx/firmware_fx_ports.rs`, tests `tests_fw_lp24_golden.rs`, `tests_fw_lp24_chain.rs`, `tools/fx_lp24_golden.py`; `docs/research/amp-types-789.md`.
