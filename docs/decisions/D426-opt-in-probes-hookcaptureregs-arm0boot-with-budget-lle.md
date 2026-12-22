### D426. Opt-in probes: `Hook::CaptureRegs`, `Arm0::boot_with_budget`, `lle_engine_run` options

- **Status:** proposed (renumber on merge; numbers D425 to D429 assigned by the main session (2026-12-21)).
- **Decided by:** research/implementation task (`claude/inspiring-keller-1siia6`); no default changes, so no owner approval needed.
- **Context:** Seeing the fault and the SY stores needed register capture at a pc, a boot budget above 1.5 G and an IRQ tick option in the engine.
- **Decision:** `Hook::CaptureRegs([u8; 4])` records registers and runs on; `Arm0::boot_with_budget` (`boot_with_options` delegates with `BOOT_BUDGET`); `lle_engine_run --irq-tick-step N --trace-sy-store --boot-gpio-ready --boot-budget`; test-only env probes in `library_flash_boot`.
- **Why:** Smallest options that answer the question; every default is unchanged.
- **Alternatives:** A separate binary (duplicates the boot code).
- **Impact:** `nord-arm/machine/hooks.rs`, `nord-lle/arm.rs`, `nord-tools/src/bin/lle_engine_run/` ([lle-engine](../specs/lle-engine.md) options table). Tests for each.
