### D460. The AM17x addresses and the timer clock are retagged VERIFIED from the public manuals and the firmware

- **Status:** accepted (renumber on merge). Tags and comments only; no behaviour or default changes.
- **Decided by:** research task (audit rows A01, A03, A18, A19).
- **Context:** The harness named peripherals from an AM1808 map recalled from memory, and the 24 MHz timer input behind `TIMER_HZ` had no source.
- **Decision:** Retag `VERIFIED` only what a command reproduces: addresses and bit numbers by `tools/check_am17x.py` (AM1705 data sheet SPRS657F, AM17x TRM SPRUH94D), load addresses by the OS container's segment table, `TIMER_HZ` by the boot's own `PRD34`, `TCR` and `CFGCHIP2` stores. `CPU_HZ` stays `ASSUMED`: PLL0 was not observed.
- **Why:** Both manuals are public and pinned by sha256, so anyone can rerun the check without committing them.
- **Alternatives:** Upgrade `CPU_HZ` from the UART divisor chain (rejected: it rests on the `ASSUMED` identity of UART2 as the DIN port and on default divider settings).
- **Impact:** `regs.rs`, `i2c.rs`, `sysbus.rs`, `boot.rs`, `tick_budget.rs`, `tools/check_am17x.py`, [lle-assumption-audit](../research/lle-assumption-audit.md) s5.
