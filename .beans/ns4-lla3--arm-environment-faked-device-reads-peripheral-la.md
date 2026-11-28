---
# ns4-lla3
title: 'ARM environment: faked device reads, peripheral layouts, stubs'
status: todo
type: task
priority: high
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A03, A18, A19 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The ARM harness answers peripheral reads by rotation: a word in `0x01C00000..0x01F00000`, `0x60000000..0x6A000000` or `0xB0000000..0xB0010000` read more than 40 times by one pc is cycled through `0xFFFFFFFF, 0, 3, 1, 0x3F, 0x10001, 0x80000000, 0x0F0F0F0F` (`crates/nord-arm/src/machine/sysbus.rs:26,32,43`, `tools/arm_emu.py:59,61`). The boot makes 557,652 such reads (`docs/research/arm-bulk-tables.md:36`); a fed SPI status once made the firmware allocate 4.1 M objects (`arm-organ-messages.md:185`), so a value can steer control flow. Around it sit stubs with no `ASSUMED` tag (flow control returns 1, SPI transfer answers 0, logger, board-config query, event insert, text measure, 25 null calls at boot, `DspAck`) and register layouts taken from the AM1808 TRM for the AM1705 (`sysbus.rs:13,16`, `i2c.rs:5,11,32`, `cpu/arm.rs:5`, `cpu/mod.rs:59`, `mem.rs:8`).

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] Census `(pc, register, value)` of every device read during boot, program load and 10 s of play (`SysBus::poll_sites`, `device_reads`), kept as addresses and counts only (D20, D128)
- [ ] Each register is named from the TI TRM; those whose value is used as data get a model; the message stream digest is compared before and after and every difference explained
- [ ] Every stub is listed with its real behaviour and whether any run reached the path it replaces
- [ ] Peripheral layout tags (`sysbus.rs:13,16`, `i2c.rs`, `cpu/arm.rs:5`, `cpu/mod.rs:59`, `mem.rs:8`, `tools/arm_i2c.py`, `arm_boot.py`, `arm_flash_model.py`) are retagged from a firmware access census against the TRM
- [ ] Boot and layout constants (`boot.rs:13-34`, `layout.rs:12`) are retagged EMPIRICAL with the `arm-lle-bench` boot command as the check
- [ ] No firmware bytes enter the repository
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
New device models the census does not call for. The keybed link (`ns4-lla2`). Time budget per tick (`ns4-lla1`).
