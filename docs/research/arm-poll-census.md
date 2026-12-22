# ARM poll-breaker census (audit row A03, bean ns4-lla3)

- **Checked:** 2026-11-28
- **Sources (local, never committed):** OS v1.66 `target/fw_unpacked/bank0_CODE.bin` and `bank0_SRAM.bin` (read only, untrusted data), the factory restore EEPROM `target/oled/eeprom.bin` (256 KB). Tool: `cargo run --release -p nord-tools --bin arm-poll-census -- <code> <sram> <eeprom>` (new, `crates/nord-tools/src/bin/arm_poll_census.rs`). Code: `crates/nord-arm/src/machine/{poll,regs,sysbus}.rs`. Wait loops were read with a disassembler outside the repository; the notes below give pcs, offsets and bit numbers only (D20, D128). Background: [lle-assumptions-audit](lle-assumptions-audit.md) A03 / A18, [arm-bulk-tables](arm-bulk-tables.md), [arm-organ-messages](arm-organ-messages.md) s10, [arm0-rust-runtime](arm0-rust-runtime.md).
- **Question:** which device-window words does the firmware really wait on, which does the old global breaker (more than 40 reads of one word by one pc force a value) only corrupt, and what changes in the ARM to DSP message stream when only the first group is answered?

**Update 2026-12-21 (D460, [lle-assumption-audit](lle-assumption-audit.md) s5):** the register names are confirmed by the AM1705 data sheet. `0x01D04000` is McASP1 (`PDIN`, `XSTAT`), `0x01E26048` is GPIO `IN_DATA23` (banks 2 and 3, not bank 1; likewise `0x01E26020` is banks 0 and 1 and `0x01E26070` banks 4 and 5), and PSC0 module 13 is the PRUSS.

## 1. Method

All numbers are counters of the virtual run, never time. The boot is the `arm-lle-bench` boot (`prepare_system`, EEPROM image, 232,822,686 virtual instructions to `0xC00A0248` with the old breaker), then the six `arm_bench::plan` phases at 200,000 instructions per 1 ms tick: `load` 800 ticks (the program-memory read-back and the DSP table sends), `idle` 300, `key1 on/off` 200 each, `key8 on/off` 200 each (MIDI note on/off through UART2). The census (`PollBreaker::census`) records, per `(word, pc)`: reads, forced reads, reads a board model (panel, I2C, UART2) answered after the breaker, and the values memory held.

## 2. What the old breaker did (`NS4_POLL_BREAKER=legacy`)

| Phase | Device-window reads | Forced by the breaker | Of those, kept (no board model overwrote them) |
|---|---|---|---|
| boot | 543,495 | 540,648 | 118,062 |
| load | 11,019 | 10,858 | 6,578 |
| idle | 4,136 | 4,136 | 2,402 |
| key1 on | 2,625 | 2,618 | 1,726 |
| key1 off | 2,561 | 2,554 | 1,662 |
| key8 on | 2,610 | 2,554 | 1,662 |
| key8 off | 2,610 | 2,600 | 1,662 |
| **total** | | **565,968** | |

Most forced reads in the first column were overwritten by the I2C, UART2 and panel models (the breaker ran first and lost). The rule also fires in steady state: 15,692 forced values reached the firmware after the boot, on 6 words. A wait loop is not what those are: a word read by a periodic driver (SPI1 receive buffer, GPIO inputs) crosses 40 reads after 40 calls and from then on delivers `0xFFFFFFFF, 0, 3, 1, 0x3F, 0x10001, 0x80000000, 0x0F0F0F0F` as device data.

## 3. The 19 words the breaker really forced

Kept fires per phase (boot / load / idle / key1 on / key1 off / key8 on / key8 off), the leave-one-out result (`NS4_ALLOW`: the allow-list is exactly the other 18 words; digest of the 15,311 messages), and the class. Peripheral names are the TI AM1808 / OMAP-L137 memory map from memory (the TRM is not in the repository): `ASSUMED`; the wait condition column is read from the firmware loop and is the check.

| Word | Peripheral (ASSUMED) | pc of the wait or read | Kept fires | Without it | Class |
|---|---|---|---|---|---|
| `0x01C10834` | PSC0 `MDSTAT13` | `0xC0069CCC` | 16 / 0 | boot hangs | **a** model: `MDSTAT.STATE = MDCTL.NEXT` |
| `0x01C14184` | SYSCFG0 `CFGCHIP2`, bit 17 `PHYCLKGD` | `0xC00646F4` | 1 / 0 | boot hangs | **a** model: bit set |
| `0x01C22050` | I2C0 `ICPDIN`, bits 0 SDA, 1 SCL | `0xC00602F4` | 1 / 0 | boot hangs | **a** model: both high |
| `0x01E00004` | USB0 `CTRLR`, bit 0 reset (self clearing) | `0xC0064628` | 8 / 0 | boot hangs | **a** model: bit 0 reads 0 |
| `0x01E12040` | SPI1 `SPIBUF` (receive data, TXFULL, RXEMPTY) | `0xC0011BB4`, `0xC0011BE0` .. | 947 / 3448 / 1222 / 910 / 862 / 862 / 862 | boot and messages equal in count, 192 FX words differ (s4) | **a** model: reads 0 |
| `0x01C32010` | PRU1 data RAM byte `+0x10` | `0xC0063704` | 8 / 0 | boot hangs | **b** boot only |
| `0x01C320A8` | PRU1 data RAM byte `+0xAA` | `0xC005B3AC` | 8 / 0 | boot hangs | **b** boot only |
| `0x01D0401C` | unidentified block at `0x01D04000`, bit 26 sampled 8 times | `0xC004EB88` | 24 / 0 | boot 546,022,687 instead of 232,822,686 instructions, same messages | **b** boot only |
| `0x01D040C0` | same block, spin while bit 5 set | `0xC004EF04` | 8 / 0 | boot hangs | **b** boot only |
| `0x01E26048` | GPIO bank 1 `IN_DATA` (pin wait) | `0xC006CD5C` | 91,456 / 0 | boot hangs | **b** boot only |
| `0x01C32074`, `78`, `7C`, `80` | PRU1 data RAM bytes (scan loop) | `0xC0063570`, `0xC0063574` | 136 / 2 / 136 / 2 / 0 | none | not needed |
| `0x01E12004` | SPI1 `SPIGCR1` (read-modify-write) | `0xC0011670` .. | 159 / 600 / 222 / 150 / 150 / 150 / 150 | none | not needed |
| `0x01E12054` | SPI1 `SPIFMT1` (read-modify-write) | `0xC00116B8` .. | 530 / 2000 / 740 / 500 / 500 / 500 / 500 | none | not needed |
| `0x01E26020`, `0x01E26070` | GPIO bank 0 / 2 `IN_DATA` | `0x800013F8`, `0xC0011C90`, `0xC024B0F0` | 24,620 / 410 / 142 / 116 / 100 / 100 / 100 (bank 2), 0 / 60 / 38 / 25 .. (bank 0) | none | not needed |
| `0x62004004` | EMIFA CS3 window | `0x800013FC` | 0 / 60 / 38 / 25 / 25 / 25 / 25 | none | not needed |

Classes follow the task: **a** a status the minimal model in `machine/regs.rs` answers deterministically (pure function of what the firmware wrote, no clock); **b** the value is data of a device we do not emulate, so the breaker stays for exactly that word, boot only; **c** never needed (also reachable: it never fires after boot, so it is dropped).

Findings worth keeping:

- **Read-modify-write is not a poll.** SPI1 `SPIGCR1` and `SPIFMT1` are read, changed and written back by the driver. The old breaker, after 40 calls, fed the rotation into the saved value of a configuration register. Plain memory semantics (a read returns what was written) are what hardware does.
- **The PRU is used.** `0x01C30000..0x01C3FFFF` is the AM1808 PRUSS map: data RAM 1 at `0x01C32000` (bytes `+0x10`, `+0x74..+0x80`, `+0xAA` are read by the boot and by a scan routine), the PRU control registers `0x01C37000` and `0x01C37800`, instruction RAM `0x01C38000`. The boot also reads the PRU control registers (`0xC0241ED4`, `0xC0241F44`, `0xC00410A0`); a PRU program load is likely but was not traced. Whether the PRU is the keybed scanner is not established, but it is the first suspect for the key-position input of row A02; it is the one board processor with no model. Hand-over note in the shared notes folder.
- **The GPIO wait is the only large boot spin.** `0x01E26048` is read 91,456 times by `0xC006CD5C`, which compares a pin of bank 1 with a level an object field names. The board signal behind the pin (a DSP handshake line is the likely one, the boot downloads five DSP images) needs the service-manual schematic; until then it stays a boot-only breaker word.

## 4. Message stream before and after

`arm-poll-census` default (per-address) against `NS4_POLL_BREAKER=legacy`, same image and EEPROM, 1,900 ticks:

| | legacy | per-address |
|---|---|---|
| boot, virtual instructions | 232,822,686 | 232,622,687 |
| messages (digest) | 15,311 (`33eae0cb165850e2`) | 15,311 (`e44e1f37eff5b7f6`) |
| `load` messages (digest) | 15,296 (`6179cb045e480a75`) | 15,296 (`ed93d1e319c1dd19`) |
| `idle`, `key1`, `key8` messages (digest, each phase) | 3 (`0cb5cb143a3b7106`) | 3 (`0cb5cb143a3b7106`) |
| reads forced after the boot | 15,692 kept, 565,968 forced in all | **0** |
| reads forced in all | 565,968 | 91,504 (all in the boot, 91,456 of them the GPIO word) |

Per message the two streams agree on path, comm, first word and pc for all 15,311. **192 of 15,311** second words differ, all in the `load` phase, all path 2 comm 0 (the FX chip, `0xC02119D0 .. 0xC0211C38`): the legacy value carries bits of an SPI receive word the rotation made up (examples: `0xC0000000`, `0x40000000`, `0xBFFFFFC8` against `0x00000000`, `0x00000038`, `0xFFFFFFC8`; other pairs differ in low bits too, such as `0x00018002`, `0xFFFE7FFE`, `0x630`). With the receive word reading 0 the words are the clean ones. The six phases of `arm-lle-bench` still give an equal state hash and equal message content between idle skipping and full execution in both modes.

Key events: `key1 on/off`, `key8 on/off` send 3 messages each in both modes, so the key path is not decided here (row A02: no key word reaches the DSP). The per-address run shows no forced read in any of those phases and `unlisted_waits` counts 7,082 reads after the boot that the old heuristic would have forced and that were left alone; a wait loop on such a word would show as a high read count per tick and, in the boot, as a hang; the boot reaches the main loop (`StopPc`) in both modes and the per-phase read counts above are small. A path the phases do not run (`.ns4p` load, USB, flash) is not covered: `unlisted_waits` is printed by `arm-poll-census` and `arm-lle-bench` so such a spin is visible.

**Boot length.** The per-address boot is 199,999 virtual instructions shorter (232,622,687 against 232,822,686). It appears as soon as `SPIBUF` is modelled: the leave-one-out run without the `SPIBUF` word (legacy rotation on it only) also stops at 232,622,685. About one wait pass of the SPI1 driver (200,000 instructions, the `CHUNK` of the boot loop) is skipped once the receive word is clean; the pc was not traced. 232,822,686 is the legacy figure that `layout/known.rs`, `lle-engine-run.md` and audit row A19 quote.

## 5. Implications

- The old rotation is no longer in the path after the boot. The allow-list is five boot-only words with their reasons (`poll.rs`, `ALLOW`); `After boot: forced reads 0` is the exit condition of `arm-poll-census` (exit code 1 otherwise).
- A word is honest when a model or plain memory answers it; the five boot words remain `ASSUMED` values (b).
- The 192 changed FX words are the only content change. They were junk bits from a made-up SPI read; the honest model reads 0, the same answer the SPI transfer stub (`Hook::SpiTransfer`) gives.

## 6. Follow-ups

- Identify `0x01D04000` (two words in the boot) and the GPIO bank 1 pin of `0xC006CD5C`: TRM and schematic, then a model or a documented constant.
- PRU: decide whether the key scan runs in the PRU (hand over to A02 / `ns4-lla2`); until a PRU model exists the PRU RAM bytes are boot-only breaker words.
- Run the census for v1.68 once its addresses are re-derived (D267); this note is v1.66 only.
- Program load from a real `.ns4p` (the Python `arm_program_load`) is not in the Rust phases; the `load` phase here is the boot's program-memory read-back.
