---
# ns4-lla3
title: 'ARM environment: faked device reads, peripheral layouts, stubs'
status: in-progress
type: task
priority: high
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Audit rows A03, A18, A19 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The ARM harness answers peripheral reads by rotation: a word in `0x01C00000..0x01F00000`, `0x60000000..0x6A000000` or `0xB0000000..0xB0010000` read more than 40 times by one pc is cycled through `0xFFFFFFFF, 0, 3, 1, 0x3F, 0x10001, 0x80000000, 0x0F0F0F0F` (`crates/nord-arm/src/machine/sysbus.rs:26,32,43`, `tools/arm_emu.py:59,61`). The boot makes 557,652 such reads (`docs/research/arm-bulk-tables.md:36`); a fed SPI status once made the firmware allocate 4.1 M objects (`arm-organ-messages.md:185`), so a value can steer control flow. Around it sit stubs with no `ASSUMED` tag (flow control returns 1, SPI transfer answers 0, logger, board-config query, event insert, text measure, 25 null calls at boot, `DspAck`) and register layouts taken from the AM1808 TRM for the AM1705 (`sysbus.rs:13,16`, `i2c.rs:5,11,32`, `cpu/arm.rs:5`, `cpu/mod.rs:59`, `mem.rs:8`).

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [x] Census `(pc, register, value)` of every device read during boot, program load and 10 s of play (`SysBus::poll_sites`, `device_reads`), kept as addresses and counts only (D20, D128): `arm-poll-census`, [arm-poll-census](../docs/research/arm-poll-census.md) (boot, the 800-tick program-memory read-back, idle, key1, key8; 1,900 ticks = 1.9 s of play, not 10 s; a `.ns4p` load is not in the Rust phases)
- [ ] Each register is named from the TI TRM (the blocks and the registers the code names are checked against the AM1705 data sheet and AM17x TRM since D460); those whose value is used as data get a model; the message stream digest is compared before and after and every difference explained: the 19 forced words were first named from the AM1808 map from memory; the value tags stay `ASSUMED` (OQ51), 5 get a model (`machine/regs.rs`), 5 stay boot-only breaker words, 9 are dropped; 192 of 15,311 FX words differ (D270). The rest of the device reads of the run (`device_reads` words the breaker never forced) are not named yet
- [x] Every stub is listed with its real behaviour and whether any run reached the path it replaces
- [ ] Peripheral layout tags (`cpu/arm.rs:5`, `cpu/mod.rs:59`, `mem.rs:8`, the `tools/` models) are retagged from a firmware access census against the TRM (2026-12-23: GPIO in `sysbus.rs` and `i2c.rs` are VERIFIED, D460; `arm_flash_model.py` is deliberately not retagged)
- [ ] Boot and layout constants (`boot.rs:13-34`, `layout.rs:12`) are retagged EMPIRICAL with the `arm-lle-bench` boot command as the check (2026-12-23: D461 retagged `boot.rs` as load addresses VERIFIED and harness sizes ASSUMED with a sensitivity each, [audit](../docs/research/lle-assumption-audit.md) s5.3; EMPIRICAL would be wrong for unfitted values, so the owner can accept that and tick)
- [x] No firmware bytes enter the repository
- [x] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [x] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
New device models the census does not call for. The keybed link (`ns4-lla2`). Time budget per tick (`ns4-lla1`).

## Summary of Changes (A03 part, 2026-11-28)

`PollMode::PerAddress` default with a boot-only allow-list and per-entry counters (`machine/poll.rs`), five stateless register models (`machine/regs.rs`), `NS4_POLL_BREAKER=legacy` for the old rule, `arm-poll-census` (exit 1 on a forced read after the boot), [arm-poll-census](../docs/research/arm-poll-census.md), D270 (proposed), OQ51, spec section in `arm0-runtime.md`. Rows A18 (layout tags) and A19 (boot constants), the stub list and the remaining boxes are open.

## Summary of Changes (rest of the row, 2026-12-21, D460, D461)

- Registers named from the public AM1705 data sheet and AM17x TRM (`tools/check_am17x.py`, 64/64); McASP1 and PRUSS identified. Device words read are listed by block ([audit](../docs/research/lle-assumption-audit.md) s5.5).
- Stubs listed with real function, hit count and sensitivity (s5.4); `Machine::stub_report`.
- Boot constants: the bean asked for `EMPIRICAL`. Load addresses and vector page are `VERIFIED`; harness sizes are not fitted against anything, so they stay `ASSUMED` with a sensitivity each (s5.3).
- `tools/arm_flash_model.py` is not retagged (flash is not attached in the lane, no public source for the parts).
- Left open: OQ51, OQ84, OQ85.

