# SHARC+ `MODE1`, `MODE2` and `PCSTK` on the ADSP-21571 simulator

Checked date: 2026-12-22

Sources: CCES 2.12.1 ADSP-21571 cycle-accurate simulator; `docs/research/sharc-seq/mode_pcstk_probe.py`, `pcstk_step_probe.py`; ArchDef XML ([cces-archdef-check](cces-archdef-check.md)).

Question: which `MODE1`/`MODE2` bits does a SHARC+ write keep, and what are bits 31:24 of a `PCSTK` entry (bean ns4-jyvo)?

## Reproduction

The probes take the `.dxe` of the 21571 census probe (`gen_census_probe.py`).

```bash
CC="/c/Analog Devices/CrossCore Embedded Studio 2.12.1"
cargo build --release -p nord-sharc --bin sharc_census_run
uv run python -I docs/research/sharc-seq/mode_pcstk_probe.py probe.dxe docs/research/sharc-seq/census21_fixture.txt --work DIR --easm "$CC/easm21k.exe" --elfdump "$CC/elfdump.exe" --census-run target/release/sharc_census_run.exe
uv run python -I docs/research/sharc-seq/pcstk_step_probe.py probe.dxe --work DIR --easm "$CC/easm21k.exe" --elfdump "$CC/elfdump.exe"
```

## Register writes

Each single bit and all ones, written and read back.

| Register | Bits kept | All ones reads |
|---|---|---|
| `MODE1` | `0xF9E7FCFF` (8, 9, 19, 20, 25, 26 read 0) | `0xF9E7FCFF` |
| `MODE2` | `0x003801F9` | `0x423801F9` |

`MODE2` reads bits 25 and 30 set whatever is written (not modelled; the classic SHARC keeps read-only identification bits there, ASSUMED). At probe entry it reads `0x42000001`.

## `PCSTK`

Read by a program instruction:

| Case | Reads |
|---|---|
| empty stack | `0x7FFFFFFF` |
| inside a `CALL` | return address, bits 31:24 clear (no `ISCALL`) |
| pushed entry written with each of bits 23..31, all ones, `0x03123456` | the written word, all 32 bits |
| inside a `DO` loop | loop start with **bit 31 set** (`0x801C0C23`) |

Read by the debugger, single-stepping:

| Case | Result |
|---|---|
| `RTS` through an entry with high bits 0, `0x01`, `0x02`, `0x80`, `0xFF` in 31:24 | returns to bits 23:0 |
| `RTI` through an entry with high bits 0, `0xFF` | returns to bits 23:0 |
| loop entry rewritten with high byte `0x00` or `0x80` | two passes, then the loop ends |
| loop entry rewritten with high byte `0x01` or `0xFF` | the loop had not ended after 12 passes of `lcntr=2` |
| one bit at a time, `lcntr=2`: bit 24 | loop does not end, `CURLCNTR` stays 2 |
| one bit at a time: each of bits 25..31 | two passes, then the loop ends, as with no high bit |
| `SFT0I` entry, first instruction of the vector | `0x281C0C2D` (bits 27 and 29 set; bits 24 and 25 clear) |

The `ADSP-21573` functional simulator differs: it fetches with bits 24 and 25 of a return address, and its interrupt and loop entries read without the high bits. The model follows the 21571.

Bits 27 and 29 of the interrupt entry (`irq_status_probe.py`, debugger reads): the high byte is `0x28` at the `SFT0I`, `SFT3I` and `TMZHI` vectors, with `MODE1` `0x200000` or `0x1010000` and `ASTATx`/`ASTATy` `0` or all ones. No ADI header names them. One reading, not tested: `0x28000000` is where the multiprocessor alias of core 1 L1 starts. A read by a program was not obtained (moving `PC` from the debugger at the vector did not redirect execution).

## Model

`set_mode1` and the `MODE2` write mask on `sharc_plus`; a `PCSTK` call entry keeps 32 bits and both return paths use bits 23:0; a `DO` entry reads with bit 31 set and a written one reads back. Tests: `sharc_plus_mode_writes_keep_only_the_implemented_bits`, `sharc_plus_pcstk_keeps_high_bits_and_rts_ignores_them`, `sharc_plus_loop_top_entry_reads_bit_31_until_written`, `sharc_plus_loop_does_not_count_down_while_bit_24_of_its_entry_is_set`.

## Implications

* The ArchDef names `ISCALL` 24 and `ISINT` 25; the 21571 simulator set neither.
* A save and restore of a loop entry must write back the word it read; the model now keeps it.

## Follow-ups

Not measured or not modelled:

* Bits 27 and 29 of the interrupt entry: meaning unknown and not read by a program (a vector patched to store `PCSTK` hung the simulator). The model reads an interrupt entry as a plain address.
* Bit 24 on a loop whose `CURLCNTR` is already 1 was not measured; the model keeps looping.
