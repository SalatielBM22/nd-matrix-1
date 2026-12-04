# SHARC interrupt vectors checked against the CCES sources

Checked: 2026-11-29.
Sources: CCES 2.12.1 `SHARC/lib/src/crt_src/int_vector_code_214xx.asm` (ADI's ADSP-214xx vector table), `SHARC/include/def21489.h` (IRPTL and LIRPTL bit defines); model `crates/nord-sharc/src/core/{vectors,interrupts}.rs`.
Question: do the vector numbering, the hardware status-stack pushes and the IRPTL/LIRPTL latch bits of the model agree with ADI's own sources?

## Method

`python tools/check_cces_vectors.py` reads both vendor files from the local CCES install (never copied into the repository, D20) and compares them with `NAMES`, `PUSHES_STATUS` and `slot()` of the model. `tools/tests/test_check_cces_vectors.py` pins the parsers with synthetic text (and runs the real check when CCES is installed).

## Findings

| Check | Result |
|---|---|
| 42 vectors, order and names | identical to the table (entry `n` at `4 * n`, four instructions each, so 12 short words: matches `VECTOR_PARCELS`) |
| Vector 7 | reserved (`RTI` x4), as `RSV7` |
| Hardware STS push | `INT_IRQ` entries only: vectors 4, 8, 9, 10, 32 = `PUSHES_STATUS`; every other vector executes `PUSH STS` itself |
| IRPTL/LIRPTL bit of each of 41 named vectors | equals `slot()` (for example `SFT0I` = IRPTL 28, `P17I` = LIRPTL 8) |

No difference found; the tags in `vectors.rs` and `interrupts.rs` are now VERIFIED against ADI sources instead of the PRM tables alone.

## Implications

* The firmware images' vector table (32 vectors of 12 parcels up to `0x12017F`) has the layout of ADI's `int_vector_code_214xx.asm`, which is where the ADI-style `JUMP dispatcher (DB); PUSH STS; ASTAT = id` sequences come from.

## Follow-ups

* `ENTRY_STALL = 4` (cycles from recognising an interrupt to the first vector instruction) stays ASSUMED. The CCES C runtime installs these vectors, so a simulator probe would run ADI's dispatcher too; the fixture would then have to include that library code. Not built.
* `SHARC/lib/src/crt_src/214xx_hdr.asm` (start-up) was compared with the firmware: no window of it occurs in the five images, see [cces-startup-boot-check](cces-startup-boot-check.md) (`libcc_src` run-time files were checked in [adi-lib-vs-firmware](adi-lib-vs-firmware.md)).

## ADSP-2157x (SHARC+) table, checked 2026-12-04

Sources: CCES 2.12.1 `SHARC/include/interrupt.h` (`__ADSP215xx__` block: `ADI_CID_*` ids, id byte 3 = vector) and `SHARC/lib/src/crt_src/int_vector_code_SC5XX.asm` (entry `n` at offset `4 * n`). `python tools/check_cces_vectors.py` compares both with `NAMES_215` of `vectors.rs` (21 named vectors, 0 differences). Numbers and names only; no vendor text is stored (D20).

| Property | ADSP-214xx (21489 cores: SY1SY2, SMP) | ADSP-2157x (FX, PNO, ORG cores) |
|---|---|---|
| Vectors | 42, `IRPTL` + `LIRPTL` | 32 (`0x80` words), `IRPTL` only |
| Vector = `IRPTL` bit = table slot | no (`P6I`..`P13I`, `P17I`, `P18I` live in `LIRPTL`) | yes |
| `PARI` 3, `ILOPI` 4, `CB7I` 5, `IICDI` 6, `SOVFI` 7, `ILADI` 8 | `IICDI` 2, `SOVFI` 3, `CB7I` 30 | as listed |
| `TMZHI` | 4 | 11 |
| `BKPI` | 6 | 12 |
| Peripherals | `P0I`..`P18I` (11, 12..) | one vector `SECI` 15 (system event controller) |
| `RINSEQI` 20, `CB15I` 21, `TMZLI` 22, `FIXI` 23, `FLTOI` 24, `FLTUI` 25, `FLTII` 26, `EMULI` 27, `SFT0I`..`SFT3I` 28..31 | `CB15I` 31, `TMZLI` 32, `FIXI`..`FLTII` 33..36, `SFT0I`..`SFT3I` 38..41 | as listed |

* MEASURED on the 21571 simulator: `SOVFI` = `IRPTL` bit 7 (`corefacts_ovf3..6`); and, with interrupts off, mode `vec` of `gen_corefacts_probe.py --plus` (`corefacts_vec_measured.txt`, 2026-12-04): a software `bit set irptl` of every bit 2..31 latches exactly that bit (reserved ones too; EMUI/RSTI not probed); the core timer expiring latches bits 11 and 22 (`TMZHI`, `TMZLI`); a wrap of `I7` / `I15` latches bit 5 / 21 and sets STKYx `CB7S` / `CB15S`; fixed overflow, float overflow, float multiplier underflow and float invalid latch bits 23, 24, 25, 26. Replayed on the model by `corefacts_vec_measured.rs`, 0 differences. Entries not probed (`PARI`, `ILOPI`, `IICDI`, `ILADI`, `BKPI`, `SECI`, `RINSEQI`, `EMULI`, `SFT0I..3I`): numbering as published by ADI, software latch measured.
* `SECI` is vector 15, the number `P4I` has in the 214xx table, so the SEC model (`SEC_VECTOR`), the PNO/ORG/FX ISR job on vector 15 and `sharc-run --irq 15` need no change. The audio ISR on vector 17 (`P6I`) and the FIFO reset on 13 belong to SY1SY2/SMP (21489) and stay on the 214xx map.
* The six images' vector table holds 32 vectors of 12 parcels (`0x12017F`, `interrupts.rs::VECTOR_PARCELS`): that is the 2157x table size (the 214xx table has 42), so the earlier note that the table follows `int_vector_code_214xx.asm` only holds for the ADI dispatcher sequences, not for the vector count.
* Status-stack push in hardware on the 2157x: `TMZHI`, `TMZLI` ASSUMED (no `INT_IRQ` form in the SC5XX table to compare).
* Where the map applies: `Core::vector_map()` is `Sharc215` when `Core::sharc_plus` is set (`enable_sc57x`, census `plus`, and `PeriphOpts::sharc_plus`, which `nord_lle::load::periph_for` sets for the FX, PNO and ORG presets since bean `ns4-vtfq`; SY and SMP stay on the 214xx map). Checked with the PNO images (the only ones in `C:/tmp/lledir3`): 12 passes of core 1 and core 2 give identical steps, pc, cycles and DM hash with and without the flag (`crates/nord-lle/tests/sharc_plus_chips.rs`), `lle_golden` `idle`, `pno-key`, `org-key`, `fx-chain` keep their pins and `--matrix` stays equal. ORG and FX images were not available, so those two presets are covered by the flag only.
* Taking the interrupts was tried on the 21571 (software `SFT0I` and the core timer through the C runtime's `adi_int_InstallHandler`, handler capturing `IMASKP` and `STKY`, status stack pre-filled to find the first `SSOV`) and is **inconclusive**: the first version showed the `SFT0I` handler running only after the 40 NOPs of the trial (late), with `IMASKP` = bit 28 in the handler (the in-service bit equals the vector number) and never ran the `TMZHI` handler; a second version with count snapshots after 4..128 NOPs did not finish within 15 minutes on the busy machine and was killed. A third attempt without the C runtime (own `iv_code` table linked through a copy of `ADSP-21571.ldf` with `$OBJECTS(iv_code)`, `-no-std-lib`, four-instruction handlers in the `SFT0I` and `TMZHI` slots reading `EMUCLK`, `STKY` and `IMASKP`) linked fine but never reached its exit breakpoint in 30 minutes of simulator time (the simulator is also starved by the other sessions' runs); `sim_run.py`'s 120 s timeout did not stop it. No version is kept in the repo. Next try: check first that a runtime-less image starts at all (a probe of three instructions), then add the handlers. Open: whether `TMZHI`/`TMZLI` push the status stack in hardware (ASSUMED), and the entry latency of the 2157x.
* Not measured otherwise: taking the interrupts (dispatch to the slot, hardware status push of `TMZHI`/`TMZLI`); `IRPTL` latching only was probed. The C runtime's dispatcher would be in the way of a status-stack check.
