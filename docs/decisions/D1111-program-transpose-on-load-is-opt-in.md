### D1111. Program Transpose is decoded from the Global block and applied on load only as an opt-in

- **Status:** accepted 2026-12-22 for the default too: the owner approved promoting verified opt-ins, so the stored value is applied by default (`--legacy-program-transpose` and `--legacy-all` opt out). The text below records the opt-in step.
- **Decided by:** pending (task from the main session, OQ64).
- **Context:** `GlobalProgramDecoded` set `transpose` to 0, so a program's own Transpose was lost on load.
- **Decision:** Decode bit 30 (enable) and bits 31..34 (value, two's complement) of block `0x2C`. `--firmware-program-transpose` applies the value when enabled; default off.
- **Why:** The ARM program recall reads those bits back as `Edt_Com_kTransposeEnable` / `Value` ([program-transpose](../research/program-transpose.md)).
- **Alternatives:** Apply by default (left to the owner; no factory program would change). Keep the field undecoded (rejected: the bits are proven).
- **Impact:** `nord-core` (`cbin/program_transpose.rs`, `engine`, `render_opts`), [cbin-and-presets](../specs/cbin-and-presets.md). Default render unchanged.
