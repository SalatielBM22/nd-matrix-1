# LLE program reverb: the ARM pump installs the reverb stages once the unit edit is delivered (native comparison not yet possible)

- **Checked:** 2026-12-17
- **Sources (local, never committed):** OS v1.66 images in `C:/tmp/lledir5` (organ EEPROM "B3 Old Forest"), `lle_golden --scenario pno-key` with `NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 NS4_LLE_BOOT_POOLS=1 NS4_LLE_FX_INSTALL=2600,50 NS4_LLE_DM_DUMP=fx1:B62C0:608`, committed [fx-type-modules.csv](data/fx-type-modules.csv), [lle-boot-slot-counts](lle-boot-slot-counts.md), [lle-fx-stage-install](lle-fx-stage-install.md) rounds 8, 9, 38 to 41, [reverb-global-cell](reverb-global-cell.md), [reverb-stage-gain](reverb-stage-gain.md).
- **Question:** does the pool mechanism of D312 also install the program reverb chain of FX core 1 (instead of inert stubs), and can the native reverb then be compared with it (tail, level, mix, GLOBAL on)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Answer in short

| # | Result | Tag |
|---|---|---|
| 1 | **Yes, with the unit edit.** With `NS4_LLE_BOOT_POOLS=1` alone the ARM installs only the 5 amp rows (`0x124AF2` x3, `0x124CD0` x2) of FX core 1. Delivering `kRvbType` (`0x1BA`) to the 12 FX unit objects (`0xC00CC4F0 (unit, 0, id, &cell)`, `NS4_LLE_FX_EDIT`, new) makes the **ARM's own pump** install the multi-tap reverb routines: `0x120FDB` x3 and `0x1211C1` x2 (types 2, 3, 11 tried), no fabricated row. Rounds 8 and 9 failed because the pools were empty (the edits set the task flags, the pump had no slot) | VERIFIED (runs below) |
| 2 | The type selects the routine pair, the enable does not: `kRvbType` 1 (Spring) installs `0x124AF2` / `0x124CD0`, 2, 3, 11 install `0x120FDB` / `0x1211C1`, as [fx-type-modules.csv](data/fx-type-modules.csv) lists per type. `kRvbEnable` alone (`0x1B8` = 1) installs only the type 1 pair; `kRvbType` alone is enough for the multi-tap pair. `kRvbAmt` (`0x1BC`, raw 64 or `64 << 16`) changes no row | VERIFIED (8 runs, `lle_golden`, 4,000 ticks) |
| 3 | **The chain is five per-bus stages.** Each of the five audio buses `DM 0xC0458 / 60 / 68 / 70 / 78` gets two rows (`+0` pre-stage `0x124CE8`, `+8` the reverb routine) in a group of 2 of the 35 rows (rows 5, 6 of each 7-row pair, `DM 0xB6418 / 0xB6454 / 0xB6490 / 0xB64CC / 0xB6508`). Buses `0xC0458 / 60 / 68` (synth A, B, C rows 7..9 of [reverb-global-cell](reverb-global-cell.md)) take the **4-frame routine `0x120FDB`**, buses `0xC0470 / 78` (piano A, B rows 5, 6) the **2-frame routine `0x1211C1`**. This answers "what is the second routine `0x1211C1`" ([reverb-stage-gain](reverb-stage-gain.md) s4): the piano buses' reverb | VERIFIED (row dump) |
| 4 | Row words written by the ARM (VERIFIED, `DM 0xB6418` ...): pre-stage `0x124CE8`: `-0.005` (`0xBBA3D70A`), `0.27` (`0x3E8A3D4A`) x2, `0.5`; reverb row: `+0.005` (`0x3BA3D70A`), `0.5` x3. Input pointer = the bus, state pointer per bus (`0xB243A`, `0xB2574`, `0xB26AE`, `0xB27E8`, `0xB2922` for the amp pair; `0xC1AE8 ..` for `0x120FDB`). These are the stage level words `reverb-stage-gain` s3 said the harness never received | VERIFIED (dump), meaning of each word ASSUMED |
| 5 | **The stage is not audible yet: the type block is saturated.** After the edit the ARM posts the reverb state with the `0x80000000 / 0x7FFFFFFE / 0xFFFFFFFE` words of D297 (`DM 0x94384 ..`): the line lengths `[obj + 0x34]`, `[obj + 0x38]` of the reverb record are still 0. Host level in the note is unchanged (-29.8 against -30.4 dB, 0.1 s windows at 14,000 ticks, -0.6 dB) and the tail after the key goes **silent** (-99.4 dB against -50.5 dB without the stage): the stage replaces the bus by a wet signal that is zero. The ARM does **no DSP read** in the 1,400 ticks after the edit (`DspReturn` log: 0 reads), so the lengths are not a DSP count; the install that sets them is still not run | VERIFIED (run, post dump, read log) |
| 6 | A 40,000-tick run with the edit stops at tick 22,400 (`pno1: pass 20254 did not return to the poll loop`); the control run of the same length completes. Not diagnosed: the saturated words are the first suspect | VERIFIED (one run), cause open |

## 2. What this means for the follow-ups of #895

| Route | State |
|---|---|
| (1) rows 5..9 against 15..19 in `sharc-fxlive`, with the stage records installed | The records now exist from the firmware, not from the host; the rows are in the table of s1.3 and can be fed to `sharc-fxlive` from the dump. The run itself needs the line lengths (s1.5), otherwise the reverb output is the saturated block |
| (2) GLOBAL on case in `tools/compare_core_lle.py` | Not added: the LLE reverb tail is silent (s1.5), so a level gap would measure the missing lengths, not the reverb |
| (3) DSoundman taper | Withdrawn in [reverb-global-cell](reverb-global-cell.md) s5 (panel controller) |

The native comparison asked for (tail, level, mix) is therefore **not made**: nothing in the native core changes, defaults untouched (D22, #883 / #884 not touched). The native opt-in tail numbers of D297 (T60 0.52 to 1.35 s) stay the only firmware reference.

## 3. Implications

- `NS4_LLE_BOOT_POOLS=1 NS4_LLE_FX_EDIT=1BA=3` is the first LLE configuration in which the firmware installs a program reverb with no host-written stage row; a pin made with it is a different run (the digest includes the edit text).
- The open quantity is one thing: who sets `[obj + 0x34]` and `[obj + 0x38]` of the reverb record. D297 wrote `0x5000` and `0x14000` as a probe (ASSUMED); the install that sets them is not among the edits tried.

## 4. Follow-ups

1. Trace the stores to `[reverb record + 0x34 / 0x38]` after the type edit (watch the record found through the unit's module pointers `unit + 0x208 .. 0x250`, [fx-type-map](fx-type-map.md) s3) and find which caller sets them; feed that caller (or the DSP value it reads) and re-run s1.5.
2. Then compare tail, level and mix against `FirmwareFx::reverb` with `compare_core_lle.py` (GLOBAL off and on: B3 Old Forest has `kEffectsRvbGlobal` = 1, [lle-fx-stage-install](lle-fx-stage-install.md) round 38), and run rows 5..9 against 15..19.
3. Diagnose the tick 22,400 fault of s1.6.

## 5. Round 2 (2026-12-18): the reverb records are found; the edit never writes the line lengths

- **Checked:** 2026-12-18. **Sources (local):** same images and command as s0 (`C:/tmp/lledir5`, `pno-key`, 4,000 ticks, `NS4_LLE_FX_EDIT=1BA=3`), plus the new opt-in `NS4_LLE_ARM_CALLS=C020FECC` and `NS4_LLE_ARM_WWATCH=LO-HI,...` / `NS4_LLE_ARM_WWATCH_FILE` (`crates/nord-lle/src/arm_wwatch.rs`: `Hook::CaptureCall` and the `RegTrace` store census armed at the first install tick, report rewritten each install pass; no guest state changes).
- **Question:** which object is "the reverb record" of D297 and does anything after the edit store `[obj + 0x34]` / `[obj + 0x38]`?

| # | Result | Tag |
|---|---|---|
| 1 | The unit module records at `unit + 0x208 .. 0x24C` hold ROM descriptor pointers at `+0x34` and unit pointers at `+0x38`, so they are not the reverb record (the two with `+0x34 = 0` at `+0x23C / +0x240` are a different class) | VERIFIED (report `unit` lines) |
| 2 | `0xC020FECC` is called 12 times in the run with `r0 = r1 =` the record (`0x91174A70`, `0x91178FF0`, `0x911898E0`, `0x9119E3D0`, `0x911B2D20`, `0x911C74E0`, `0x911DBCA0`, `0x9118DD40`, `0x911A27E0`, `0x911B7130`, ...), `lr = 0xC021203C`, `r2 = 0`: the records are the reverb records (that they belong to the 12 FX units is ASSUMED: 12 records, 12 units; addresses are deterministic for this image and run) | VERIFIED (capture, one run) |
| 3 | After the edit the ARM stores `+0x4 .. +0x30` of every record (`0xC0211FA0 .. 0xC02121F0`: `0.4`, `0.0575`, `30.0`, `5.0`, `100.0`, `1.0`, `0.8`, `1.0`, `0.419`, ...) and **no store at `+0x34` or `+0x38`**, in any of the 12 records, in 4,000 ticks (156 stores in the 12 windows of 0x80 bytes) | VERIFIED (census, 1 run) |
| 4 | So the lengths are not part of the edit dispatch `0xC00CC4F0`; some other firmware path sets them (a `str [rX, #0x34 / #0x38]` scan of `bank0_CODE.bin` finds 40+ sites in `0xC0200000 .. 0xC0240000`, none tied to this class yet). The census starts at the first install tick (2,600), so a boot-time writer is not excluded, but the fields read 0 at that tick | VERIFIED (census), candidates unranked |

The Amp To Rotary half is unchanged and not re-measured: [leslie-gate](leslie-gate.md) (D148) shows amp type 7 sends the same PNO core 1 words as type 0 and never `0x1256AD`, the FX cores' Leslie routine is absent from the static images ([b3-leslie-fx-chip](b3-leslie-fx-chip.md), D135), and the 2 programs of [audio-remaining](audio-remaining.md) row 22 cannot be picked without the factory bank, which is not in `.reference/` of this checkout. No claim beyond those notes.

Follow-ups (replace s4.1): (1) trace the writers of `+0x34 / +0x38` by arming the census from tick 0 (boot) on the 12 records, or `CaptureCall` the 40 candidate sites; (2) once set, re-run s1.5 and compare with `FirmwareFx::reverb`; (3) an Amp To Rotary capture needs a program with amp type 7 from the factory bank.

## 6. Round 3 (2026-12-20): boot-time reverb line lengths served from `PoolDm`

- **Checked:** 2026-12-20. **Sources (local, never committed):** OS v1.66 `bank0_CODE.bin` / v1.68 `bank0_CODE.bin`, `C:/tmp/lledir5` (`FX/core1_sram.bin`, `FX/core2_sram.bin`, `PNO/core1_sram.bin`), `lle_golden --scenario pno-key` with `NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 NS4_LLE_BOOT_POOLS=1 NS4_LLE_FX_INSTALL=2600,50 NS4_LLE_FX_EDIT=1BA=3 NS4_LLE_DM_DUMP=fx1:94384:18`.
- **Root cause (VERIFIED, disassembly of v1.66/v1.68 `bank0_CODE.bin`):** the writer of `[obj + 0x34]` and `[obj + 0x38]` is **inline in the FX unit constructor** (`0xC01155EC` in v1.66, `0xC01156EC` in v1.68, delta `+0x100`), entry at `0xC0117328` (v1.68 `0xC0117428`). It does **not** use program reverb type or size; it indexes the 12-row BSS table `0xC0548A78` (stride `0x10`) by registered row `0..11` (fallback `4` when row `== 0xFFFF` at `0xC011633C`), and reads two DSP SRAM words per row:
  - `[obj + 0x34] = DSP[base + 0x24]` via path-2 `bl 0xC0011B60` at `0xC011738C` (v1.68 `0xC011748C`), or path-1 `bl 0xC0066E64` at `0xC0117630` (v1.68 `0xC0117730`);
  - `[obj + 0x38] = DSP[base + 0x48] << 1` via path-2 `bl 0xC0011B60` at `0xC0117770` (v1.68 `0xC0117870`), or path-1 `bl 0xC0066E64` at `0xC011745C` (v1.68 `0xC011755C`); shifted left by 1 at `0xC0117488` (v1.68 `0xC0117588`).
- **SRAM values (VERIFIED):** all 12 rows across `FX/core1_sram.bin` (rows 0..4), `FX/core2_sram.bin` (rows 5..9), and `PNO/core1_sram.bin` (rows 10..11) carry `[base + 0x24] = 0x00000C44` (`3140`) and `[base + 0x48] = 0x00005000` (`<< 1 = 0xA000 = 40960`). `0xA000` matches the exact lower edge of the plateau measured empirically in `tools/fx_rvb_tap_probe.py`.
- **Change (`crates/nord-lle/src/boot_pools.rs`, opt-in `NS4_LLE_BOOT_POOLS=1`, v1.66 only):** `install()` now also attaches `Hook::PoolRead` at the two path-2 sites (`REVERB_LEN_READ_SITES = [0xC011_738C, 0xC011_7770]`) when each holds a `bl`, reusing `PoolDm` and `Machine::add_hook`. No changes to `crates/nord-arm`, `crates/nord-core`, or defaults.
- **Measured before / after (`pno-key`, 14,000 ticks, `FX_EDIT=1BA=3`):**

| Metric | Before (`BOOT_POOLS=1`, unhooked) | After (`BOOT_POOLS=1` + reverb sites) | Delta |
|---|---:|---:|---:|
| `DM 0x94384..0x9438C` | `80000000 7ffffffe 7ffffffe fffffffe ...` (saturated) | `0000003e ffffffc0 00000090 ffffffaa 000000f2 ...` | non-saturated |
| `host` hash | `1680e5aa88bf3ef9` (peak `3d7eaf48`) | `672b3f2399615343` (peak `3db4b805`) | changed |
| `0.20–0.30 s` (note) | `-29.75 dB` RMS / `-24.13 dB` peak | `-28.60 dB` RMS / `-21.42 dB` peak | `+1.15 dB` |
| `0.30–0.40 s` | `-31.52 dB` RMS / `-24.17 dB` peak | `-29.54 dB` RMS / `-21.09 dB` peak | `+1.98 dB` |
| `0.40–0.50 s` (tail) | `-96.99 dB` RMS / `-82.61 dB` peak | `-39.59 dB` RMS / `-32.00 dB` peak | `+57.40 dB` |
| `0.50–0.58 s` (tail) | `-129.97 dB` RMS / `-105.76 dB` peak | `-47.49 dB` RMS / `-36.56 dB` peak | `+82.48 dB` |
| 40,000-tick run | stopped at tick 22,400 (`pno1: pass 20254`) | completed (72,336 frames, `nonfinite=0`, peak `3db4266a`) | fault gone |

- **Remaining:** compare tail / level / mix against `FirmwareFx::reverb` (GLOBAL off and on); Amp To Rotary stays blocked on a factory-bank program with amp type 7 (D148).
