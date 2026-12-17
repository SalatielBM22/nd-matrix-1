# LLE boot slot counts: the DSP's own pool sizes make the ARM install the PNO chain without `FxInstallAt`

**Checked:** 2026-12-16
**Sources (local, never committed):** the v1.66 ARM image (`tools/arm_xref.py dis bank0_CODE.bin 0xC0227D60 0xC0228500`), the DSP boot images `FX/core{1,2}_sram.bin`, `PNO/core1_sram.bin`, `lle_golden --scenario pno-key --ticks 3000` with `NS4_LLE_FIR_ACCEL=1 NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2`, `NS4_LLE_DM_DUMP=pno1:C2E00:576`, `Hook::Capture` at `0xC0228394`. Numbers and addresses only.
**Question:** can the LLE serve the ARM the DSP's real boot slot counts so that the firmware's stage pump (`0xC021D928 / DA80 / DC14`) installs the PNO core 1 chain (`0x1256AD`) by itself, and what frees the pool slots on hardware ([b3-leslie-pump-install](b3-leslie-pump-install.md) item a, [b3-leslie-fir-accel](b3-leslie-fir-accel.md) follow-up 3)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Answer in short

| # | Result | Tag |
|---|---|---|
| 1 | The pump constructor `0xC0227D60` reads, per stage pool, one DSP word through the SPI word read `0xC0011B60` (call site `0xC0228394`: `r1` = comm, `r2` = `0x28000000 + 4 * DM word` with bit 23 = core 2, `r3` = destination) and allocates that many `0x14`-byte slot objects (`0xC02281FC..0xC0228240`: kind `r8++`, free byte `+0x12 = 1`). 24 reads at boot: FX 20 (5 and 2 per amp unit pair), PNO 4 | VERIFIED (`Hook::Capture`, listing) |
| 2 | The words are in the DSP boot images: PNO core 1 `DM 0xC2F49 / 0xC2F83 / 0xC2FBD / 0xC2FD7` = `7, 7, 3, 1` (18 rows, kinds `0x46..0x57`), FX core 1 and 2 `DM 0xB64A1, 0xB64CB, ...` = `5, 2` repeated. This equals what the unicorn trace of [b3-leslie-fir-accel](b3-leslie-fir-accel.md) s3 read | VERIFIED (`od` of the images, same words as the capture) |
| 3 | The harness never gave the constructor those words. `Hook::ZeroR5` at `0xC02281F0` is moot in the v1.66 boot (`r5` is already 0 there: the unhooked SPI read answers 0), so every pool was empty and the pump skipped each task at `0xC021F408` | VERIFIED (`r5` printed at the hook, 24 of 24 = 0) |
| 4 | **Serving the image words (`NS4_LLE_BOOT_POOLS=1`) makes the ARM install the PNO chain with no `FxInstallAt`**: the run with only `NS4_LLE_BOOT_POOLS=1` and the run with it plus `NS4_LLE_FX_INSTALL=1000,25` have the same `pno1` / `host` hashes (`c71aaf5cbd42d65f` / `a5194b6652c2e2aa`, 3,000 ticks); `fx1`, `fx2`, `pno2` hashes and post counts are unchanged | VERIFIED (run) |
| 5 | The chain is **not byte identical** to the `FxInstallAt` one: both hold the same 18 stage rows (the sorted word lists of `DM 0xC2E00..0xC3040` differ only in two head links), but 31 words differ, because the rows sit in other chain heads. `FxInstallAt` assigns rows to pools by `first = 5 * filled % rows` (ASSUMED); the firmware assigns kinds from the DSP counts, pools in constructor order starting `0x54 (3), 0x57 (1), 0x46 (7), 0x4D (7)`. The count-driven placement is the firmware's, so it supersedes the ASSUMED one when `NS4_LLE_BOOT_POOLS=1` | VERIFIED (dumps), placement reading ASSUMED until a head is checked against hardware (none exists) |
| 6 | What creates the free slots on hardware: **nothing releases them, the constructor creates them already free** (`str 0x10000` to `[slot + 0x10]`) from the DSP's counts. The fabricated slots of `FxInstallAt` answered a missing read, not a missing release. A slot freed after its row is installed (state 4) was not observed in 3,000 ticks and is not needed for the first chain | VERIFIED (constructor listing, run); later release not tested |

## 2. Opt-in switch

`NS4_LLE_BOOT_POOLS=1` (default off, D22 / D136) boots `Arm0` with `Machine::serve_pool_counts`: `Hook::PoolRead` at `0xC0228394` answers from `PoolDm` (the loaded DSP images) and `spi_count_check` stops zeroing `r5`. Only the v1.66 image with a `bl` at the site qualifies; any other image boots as before. `NS4_LLE_FX_INSTALL` stays as the fallback.

## Implications

- OQ42 item (a) is answered: the pump needs no fabricated slots, only the DSP's boot counts; the install trigger is the ARM's own scheduler.
- B3 Leslie LLE runs can drop `NS4_LLE_FX_INSTALL` (set `NS4_LLE_BOOT_POOLS=1`); the chain placement changes (row 5), so the earlier hashes and the census of [b3-leslie-fir-accel](b3-leslie-fir-accel.md) s4 were made with the assumed placement.

## Follow-ups

1. Re-run the 26-program census with `NS4_LLE_BOOT_POOLS=1` to see whether the placement moves any level.
2. Slot release after install (state 4 back to free) and a recall after boot, with real counts.
3. The `pump host` calls (`FxInstallAt` pumps every N ticks) are still the only thing that proved a pump run is not needed; the ARM ran it itself here, source not traced.
