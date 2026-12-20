# PUMP Master Clock word: the writer is a PNO core 1 accumulator fed by one ARM tempo word (OQ36, D316)

- **Checked date:** 2026-12-17
- **Sources (local, never committed):** OS v1.66 `target/fw_unpacked/bank0_CODE.bin` and `bank0_SRAM.bin` (ARM harness, `tools/arm_pump_clock.py capture`), PNO core 1 SRAM image `target/PNO/core1_sram.bin` (listing `sharc-disasm ... 0x240600 0x24C700`, pc = byte offset, `sharc-live --pno`), `target/bulk/boot_log.jsonl`. Builds on [pump-dsp-source](pump-dsp-source.md) (D152), [fx-mod-types](fx-mod-types.md) s7.2 (D149), [arm-tick-timers](arm-tick-timers.md), [arp-fw-vs-native](arp-fw-vs-native.md) s3. Firmware only: no hardware clip is used or needed. Numbers and addresses only.
- **Question:** who writes `DM(0xC0230)` (OQ36), at what rate, with what span and zero point?

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| Who reads the Master Clock position on the ARM? | `0xC023DE74` (pattern position updater): `0xC0011B60(handle, comm, dm word, &out)`, comm `1` = PNO, DM word from the table `0xC0549DE8` = `0xB0164`, `0xB0166`, `0xB0168`, `0xB016A` (system byte addresses `0x282C0590 + 8 k`); the word is used as `out >> 8` (24 bit, wrap `0x1000000`). | VERIFIED (listing, table read from the booted image) |
| Who writes `DM(0xB0164)`? | **PNO core 1 routine at pc `0x242368`**: `R3 = DM(0xB0164)`, `MRF = {R3, R4} + R1 * R2` (fractional MAC, `R1 = DM(0xB016E)`, `R2 = DM(0xB0170) = 0x800000`), `DM(0xB0164) = R3`, copies in `DM(0xB016C)` and `DM(0xB03F9)`. Image defaults `DM(0xB016E) = 0xA4500`, `DM(0xB0170) = 0x800000`. | VERIFIED (listing + LLE run) |
| Step per pass | `R1 >> 8`, floor, no carry (`R4` is not kept): `sharc-live --pno`: 12,988 at `0x32BC1C` (`R1 / 256` = 12,988.1), 12,369 at `0x3051A1` (12,369.6), 20,616 at `0x50880D`, 3,092 at `0xC1468`, and 0, 0, 0, 1, 1, 1, 1, 2 at `0x7F, 0x80, 0x81, 0x17F, 0x180, 0x181, 0x1FF, 0x200`; 100 passes add exactly 1,298,800 at `0x32BC1C`. | VERIFIED (LLE) |
| Who writes `R1 = DM(0xB016E)`? | **The ARM**, store `0xC023D7B4` (the generic path 2 sender), once per program recall / boot with the program's tempo: `R1 = round(bpm * 2^40 / (960 F))`, `F = 43,402.34375 Hz`, 26,388.54 per BPM. 30 / 90 / 120 / 126 / 200 BPM give `0x0C1468 / 0x243D39 / 0x3051A1 / 0x32BC1C / 0x50880D`, 5 of 5 exact ([data](data/pump-clock-arm-words.csv)). | VERIFIED (ARM harness, 5 tempos) |
| Span of the word | Passes run at `F / 2` (two frames per call). Wrap = `2^32 / (R1 >> 8) / (F / 2)` s = **32 beats** at every tempo (error from the floor of the step: 0.005 % at 120 BPM, 0.03 % at 30 BPM). The "32 beats" of D130 / D149 was a fit; it is now a consequence of the ARM constant. | VERIFIED |
| Zero point and reset | The word starts at 0 with the DSP and **no ARM write ever resets it**: no store to `0xB0164..0xB016D` in the 96,111 boot messages, none in 1,500 ticks of A:25 after the boot. A tempo change only changes the slope; the duck phase is the beats since the DSP start, not since the Master Clock start. | VERIFIED (boot log, run); runtime tempo edit path not run (open) |
| Is `DM(0xC0230)` this word? | **Yes — transfer resolved (D353, [oq36-pno-fx-transfer](oq36-pno-fx-transfer.md)).** `DM(0xB03F9)` is only a local copy; PNO core 1 writes `R3` via MP aliases `DM(0xB015C)` (`0x0A2B0024` / `0x0A2C0024`) and `DM(0xB015E)` (`0x0A2B004C` / `0x0A2C004C`) into PNO core 2 TX buffer `(x=0/1, y=36)` (`0x200040D8` / `0x200040F4`), received by FX 2D RX (`0x20004148` / `0x20004164`) at FX core 1/2 `DM(0xC0230)` / `DM(0xB00B0)`. At A:25 (`N` = 32, 126 BPM) this gives `32 * 126 / 60 / 32` = 2.10 Hz (clip measured 2.098 Hz). | VERIFIED (descriptors + live ping-pong) |
| Rate with no sync | Free run 6.108 Hz at rate 73 stays [arm-tick-timers](arm-tick-timers.md) s4 (own counter, VERIFIED law). | VERIFIED |

## 2. What was traced

1. **Reader.** `0xC023DE74 (obj)`: index `i = (flag ^ 1) + 2 * [obj + 0x14]`, `r1 = [0xC0549DE8 + 16 i]` (= 2), `r7 = [... + 4]` (the DM byte address), `r5 = [0xC02B7718 + 4 r1]` (= 1, direct read), comm `[0xC02B76F8 + 4 r1]` = 1. After the read `pos = out >> 8`; `pos` below the previous one adds `0x1000000` (wrap); the new position is handed to every listener (vtable `+4`). A path 2 branch (`r5 == 0`) goes through `0xC0066E64` instead.
2. **Writer routine.** `0x24235C..0x2423BA` of the PNO core 1 image: load of the pointer pair `DM(0xB0162) = 0xB0164`, `DM(0xB0163) = 0xB0168`, two accumulators (the second steps `0xA4500 >> 8` = 2,629 per pass at its image default; its use is not traced), output copies through `DM(0xB015A..0xB015E)`, then `DM(0xB03F9) = DM(0xB016C)`, `DM(0xB03FB) = DM(0xB016D)`.
3. **ARM writer of the tempo.** A boot with the program in the EEPROM and the real EMIFA port capture (`tools/arm_pump_clock.py capture`) logs `PNO core 1 DM 0xB016E <R1> pc 0xC023D7B4`; the default boot (`boot_log.jsonl`) logs `0x3051A1` (120 BPM). The 5 tempos come from A:25 with `tempo_bpm` patched through `ns4 convert --to-json / --to-ns4p`.
4. **LLE.** `sharc-live target/PNO/core1_sram.bin --pno`, `M 0xB016E R1`, `P 1`, `P 1000`, `D 0xB0164 1` (`tools/arm_pump_clock.py live`).

## 3. Routes eliminated

| Route | Why it does not carry the word |
|---|---|
| SMP image stores to the frame head (D152) | already negative; the counter is on PNO |
| ARM message to FX, SMP or ORG | none; the one tempo store goes to PNO core 1 and is sent at load, which is why the 1.25 s window after the load of D152 saw none |
| Periodic ARM refresh | none (A:25, 1,500 ticks: only `0xB03FF` / `0xB03FE` of the rotor stage) |
| `c[-0x15]` counter reset on a counter change (D130) | not the clock source under MST CLK: it feeds the own phase only (D149) |
| An engine start reset | none found: the accumulator is never written by the ARM |
| Static PNO descriptor scan ([oq21-oq36-verification](oq21-oq36-verification.md), D344) | `tools/oq21_oq36_check.py`: 0 hits for `0xB03F9`, `0x282C0FE4`, `0x282C0590`, `0xC0230`, `0x283008C0`, `0x28300830`, `0x283008D0` across `core1_l2.bin`, `core2_l2.bin`, `core1_sram.bin`, `core2_sram.bin`; only `0xB0164` appears once at `core1_sram.bin` offset `0x2C0588` (`DM(0xB0162)` pointer) |

**v1.68 ARM bindings (`VERIFIED`, [data/arm-addr-v166-v168.csv](data/arm-addr-v166-v168.csv), D344):** `0xC023D7B4 -> 0xC023DB1C` (`code`, support 16), `0xC023DE74 -> 0xC023E1DC` (`code`, support 8), `0xC0011B60 -> 0xC0011BCC` (`code`, support 8), `0xC0066E64 -> 0xC0066EB0` (`code`, support 8). Tables `0xC0549DE8`, `0xC02B7718`, `0xC02B76F8` are not in the translation table.

## 4. Native engine

`fx/fw_pump_clock.rs` already wraps once per 32 beats and starts at 0 at the sync switch (restart in `FwMod1Rest::set_clock_period`). The span is now VERIFIED, not ASSUMED; the zero point differs: the firmware never restarts the word. Opt-in `FirmwareFx::pump_clock_law` (`--pump-clock-law`, off in `DEFAULT` / `ALL` / `PARITY`) runs the exact PNO accumulator (`FwClock`: `word += R1 >> 8` per `F / 2` passes with the ARM word law `arm_increment`) and does not restart at the sync switch; the word is owned by the chain (`LayerFxChain::pump_clock`), not by the Mod 1 stage, and steps on every processed frame at the chain tempo, so Mod 1 Off, a PUMP type change (10 to 11 rebuilds the stage) and an unsynced start do not reset or skip it. Default rendering is unchanged. Differences between the two models: phase after a sync switch (the default restarts), the `>> 8` floor (0.005 % tempo error at 120 BPM). Tests: `fw_pump_clock` (`the_arm_word_follows_the_law_at_five_tempos`, `the_word_steps_r1_shr_8_per_pass`, `one_wrap_is_32_beats_at_every_tempo`, `the_firmware_clock_free_runs_from_zero_and_ignores_a_tempo_change`), `fx/tests_fw_pump_sync.rs` (`the_law_clock_does_not_restart_at_a_sync_switch`, `the_law_clock_runs_before_the_first_sync`, `the_law_clock_keeps_running_with_mod1_off_and_across_a_pump_type_change`), `render_opts` (`pump_clock_law_parses_summarizes_and_applies_to_fx_chains`), `tools/tests/test_arm_pump_clock.py`.

## 5. Interaction with D312 (`NS4_LLE_BOOT_POOLS=1`) and the installed stage chain

The word is produced by the static PNO core 1 image and the ARM tempo store; the FX copy `0x1213FB` is in the static FX image. Neither depends on the stage pool or the chain rows that D312 and `FxInstallAt` install: they hold the PNO chain rows (Leslie, filters), not the clock accumulator. What the chain installs is the PUMP routine instance itself (pointer `c[-29]` and `N` written by the ARM handler of `kFx1RateClkDiv`, D149). By construction D312 does not change the word; an LLE run with `NS4_LLE_BOOT_POOLS=1` was not made here.

## Implications

- OQ36 is answered for the writer, span, rate and zero point; the PNO to FX transfer of the word is the one open link.
- A program recalled on the keyboard or on the LLE shows the duck at an arbitrary phase of the beat (beats since the DSP start modulo 32 divided by the division), not on the beat of a clock start. The default native model (zero at the sync switch) is a convenience.
- The same PNO word is the Master Clock position of the ARP (OQ39): `0xC023DE74` reads it, so OQ39's "SPI source" is this accumulator. Position units: 1 beat = `2^24 / 32` = 524,288 units of `out >> 8`, which is the `2^19` the arp capture ASSUMED ([arp-fw-vs-native](arp-fw-vs-native.md) s3); now VERIFIED by the same law.

## Follow-ups

1. Decode the PNO to FX transfer of `DM(0xB03F9)` into the FX strip `0xC0230` (run PNO and FX live together, or read the SPORT descriptors at run time).
2. Run a runtime tempo edit (Master Clock tempo change from the panel) to see whether the ARM sends `R1` again (store `0xC023D7B4`) and whether it ever writes the position.
3. Trace the second accumulator (`DM(0xB0168 / 0xB016F)`, default step 2,629 per pass) and the other two position entries `0xB0166`, `0xB016A`.
4. Feed the engine's Master Clock to the arp phase with the verified law (OQ39).
5. An LLE run with `NS4_LLE_BOOT_POOLS=1` to confirm D312 leaves the word alone.

## Reproduce

```
uv run --with unicorn --with capstone python tools/arm_pump_clock.py capture <program.ns4p>
python tools/arm_pump_clock.py live target/PNO/core1_sram.bin target/release/sharc-live
```
