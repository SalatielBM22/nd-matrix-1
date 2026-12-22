# OQ21 & OQ36 Verification: FX Type Pairs, Biquad Table `0x2F730C`, Stage Gain Table `0x2AE5B4`, and PUMP Master Clock Path

- **Checked:** 2026-12-20
- **Sources (local, read-only, never committed):**
  - OS v1.66 `target/fw_unpacked/bank0_CODE.bin`
  - OS v1.68 `target/fw168/unpacked/bank0_CODE.bin`
  - `target/PNO/{core1_l2,core2_l2,core1_sram,core2_sram}.bin`
  - `target/release/sharc-live.exe`
  - Derived repo tables: [data/fx-type-modules.csv](data/fx-type-modules.csv), [data/arm-addr-v166-v168.csv](data/arm-addr-v166-v168.csv), [data/pump-clock-arm-words.csv](data/pump-clock-arm-words.csv)
  - Tools: `tools/oq21_oq36_check.py`, `tools/arm_pump_clock.py`, `capstone` (local read-only check)
  - No firmware bytes or disassembly are included in this note.
- **Question:** Independently verify (A) OQ21's claims about the four 12-valued FX type IDs, the `0x2F730C` biquad table layout/indexing/v1.68 offset, and the `0x2AE5B4` stage gain table; and (B) OQ36's claims about the ARM tempo sender `0xC023D7B4`, the PNO core 1 accumulator at pc `0x242368`, the v1.68 ARM bindings, and the static PNO descriptor scan for `DM(0xB03F9) -> DM(0xC0230)`.

---

## 1. OQ21 — FX type pairs, biquad table `0x2F730C`, and stage gain table `0x2AE5B4`

### 1.1 Four FX type IDs select modules in even/odd pairs

- **Tag: VERIFIED** ([data/fx-type-modules.csv](data/fx-type-modules.csv), 437 data rows; documented in [fx-contexts](fx-contexts.md) s4).
- `kFx1Type`, `kFx2Type`, `kRvbType`, and `kDlyFbFxType` are 12-valued and select modules in even/odd pairs (two types per module, differing by parameter data written by the handler) rather than through a flat type-to-function pointer array.
- None of the 20 FX module list addresses in [fx-contexts](fx-contexts.md) appear in [data/arm-addr-v166-v168.csv](data/arm-addr-v166-v168.csv) (only `0xC00CC4F0 -> 0xC00CC544` and `0xC00D051C -> 0xC00D0570` match with `kind=code, support=8`; `0xC010E36C` is `unmapped`).

### 1.2 Biquad table `0x2F730C` layout, literal pool, and `[r0 + 0x1C8]` selector

- **Dimensions & bounds (`VERIFIED`):**
  - v1.66 `bank0_CODE.bin` offset `0x2F730C` (VA `0xC02F730C`), end `0x2F970C`, size **9,216 bytes** (`0x2400`).
  - `3 groups × 6 rows × 128 cols` little-endian IEEE 754 `f32` (`512` bytes/row, `3,072` bytes/group). All 2,304 entries are finite.
  - Bounded cleanly on both sides: row `-1` (`0x2F710C`) spans `-2.73997 .. 28` (non-table values), and row `18` (`0x2F970C`) is the separate 128-entry `0.1 .. 10.0` Q curve (`firmware_q`).
- **v1.68 exact match (`VERIFIED`):** exact 9,216-byte match in v1.68 `bank0_CODE.bin` at offset `0x2F76AC` (VA `0xC02F76AC`, delta **`+0x3A0`**).
- **Single literal pool reference (`VERIFIED`):**
  - `0xC02F730C` appears **once** in v1.66 `bank0_CODE.bin`, at literal pool address `0xC01BF094`, loaded by `0xC01BF3CC` inside function `0xC01BE108`.
  - `0xC02F750C`, `0xC02F770C`, `0xC02F7F0C`, and `0xC02F8B0C` have 0 literal pool hits.
  - `0xC01BE108` itself appears once in a literal pool, at `0xC01EEBBC`.
- **Group selector & row-pointer switch inside `0xC01BE108` (`VERIFIED` via local capstone check):**
  - Reads `[r0 + 0x1C8]` and stores 6 row-base pointers at `[sp+0x1C]`, `[sp+0x20]`, `[sp+0x18]`, `[sp+0x14]`, `[sp+0x10]`, `[sp+0x0C]` (`A, B, A', B', C, C'`):

| `[r0 + 0x1C8]` | Branch | Literal pool word(s) | `[sp+0x1C]` (`A`) | `[sp+0x20]` (`B`) | `[sp+0x18]` (`A'`) | `[sp+0x14]` (`B'`) | `[sp+0x10]` (`C`) | `[sp+0x0C]` (`C'`) |
|---|---|---|---|---|---|---|---|---|
| `1` | `0xC01BF3CC` | `0xC01BF094` = `0xC02F730C` | `0xC02F730C` (row 0) | `0xC02F750C` (row 1) | `0xC02F770C` (row 2) | `0xC02F790C` (row 3) | `0xC02F7B0C` (row 4) | `0xC02F7D0C` (row 5) |
| `0` / default | `0xC01BEFD8` | `0xC01BF074` = `0xC02F8310`, `0xC01BF078` = `0xC02F7F08` | `0xC02F7F0C` (row 6) | `0xC02F810C` (row 7) | `0xC02F830C` (row 8) | `0xC02F850C` (row 9) | `0xC02F870C` (row 10) | `0xC02F890C` (row 11) |
| `2` | `0xC01BE128` | `0xC01BF018` = `0xC02F8B10` | `0xC02F8B0C` (row 12) | `0xC02F8D0C` (row 13) | `0xC02F8F0C` (row 14) | `0xC02F910C` (row 15) | `0xC02F930C` (row 16) | `0xC02F950C` (row 17) |

- **Column interpolation (`VERIFIED`):** at `0xC01BE4A8..0xC01BE4FC`, rows are indexed by byte offset `sb` (`4 * idx`, `idx` in `0..127`) and linearly interpolated using soft-float helpers `0xC0270A38` (sub), `0xC0270C80` (mul), `0xC0270A3C` (add) with fraction `r8`. (Note: the last call for the second row is at `0xC01BE4FC`, slightly past `0xC01BE4F4`.)
- **Cross-group ratios at `i=0` (`VERIFIED`):** `A, B, A', B'` have `g1/g0 ≈ 1.93–2.00` and `g2/g0 ≈ 0.50–0.52`, while `C, C'` are near `1.0` across all three groups (`0.993–1.004`). Consumer remains **`ASSUMED`** (`LP24`/`HP24` or another 3-mode swept filter bank, not Amp EQ).

### 1.3 Stage gain table `0x2AE5B4`

- **Tag: VERIFIED** (`tools/oq21_oq36_check.py`).
- v1.66 `bank0_CODE.bin` offset `0x2AE5B4`, **19 little-endian `f32`** (76 bytes): `i=0` `0.251189`, `i=12` `1.000000`, `i=18` `1.995262`, matching `10^((i-12)/20)` with max abs error **`9.238e-07`**.
- Exact 76-byte match in v1.68 `bank0_CODE.bin` at offset **`0x2AE91C`** (VA `0xC02AE91C`, delta **`+0x368`**).
- **0** literal pool hits for `0xC02AE5B4` in v1.66 `bank0_CODE.bin`. Consumer remains unknown.

---

## 2. OQ36 — PUMP Master Clock tempo sender, accumulator, and static PNO scan

### 2.1 ARM bindings across v1.66 and v1.68

- **Tag: VERIFIED** ([data/arm-addr-v166-v168.csv](data/arm-addr-v166-v168.csv)):

| Role | v1.66 | v1.68 | Kind / Support |
|---|---|---|---|
| ARM tempo sender (`DM(0xB016E)`) | `0xC023D7B4` | `0xC023DB1C` | `code`, 16 |
| ARM position updater | `0xC023DE74` | `0xC023E1DC` | `code`, 8 |
| ARM SPI/comm read | `0xC0011B60` | `0xC0011BCC` | `code`, 8 |
| ARM path-2 fallback | `0xC0066E64` | `0xC0066EB0` | `code`, 8 |
| Tables `0xC0549DE8`, `0xC02B7718`, `0xC02B76F8` | as listed | not in table | — |

### 2.2 Tempo word formula and live PNO accumulator

- **Tag: VERIFIED** ([data/pump-clock-arm-words.csv](data/pump-clock-arm-words.csv) + `tools/arm_pump_clock.py live` on `target/PNO/core1_sram.bin` with `sharc-live.exe`):
  - `R1 = round(bpm * 2^40 / (960 * F))`, `F = 44,444,000 / 1024 = 43,402.34375 Hz`.
  - All 5 recorded tempos (30, 90, 120, 126, 200 BPM) match the formula exactly: `0x0C1468`, `0x243D39`, `0x3051A1`, `0x32BC1C`, `0x50880D`.
  - Wrap period (`(2^32 / (R1 >> 8) / (F / 2)) * (bpm / 60)` in beats): `32.004216` (30 BPM, `0.0132%`), `32.000766` (90 BPM, `0.0024%`), `32.001629` (120 BPM, `0.0051%`), `32.000273` (126 BPM, `0.0009%`), `32.000076` (200 BPM, `0.0002%`).
  - Live `sharc-live --pno` run matches `step_per_pass = R1 >> 8` on all 9 vectors: `0x7F -> 0`, `0x80 -> 0`, `0x17F -> 1`, `0x180 -> 1`, `0x200 -> 2`, `0x32BC1C -> 12988`, `0x3051A1 -> 12369`, `0x50880D -> 20616`, `0xC1468 -> 3092`.
  - At A:25 (126 BPM, `N = 32`), predicted duck rate is `2.100000 Hz` (`EMPIRICAL` agreement with the 2.098 Hz clip reported in [pump-clock-writer](pump-clock-writer.md)).

### 2.3 Negative static PNO descriptor scan for `DM(0xB03F9) -> DM(0xC0230)`

- **Tag: VERIFIED** (negative static scan via `tools/oq21_oq36_check.py`).
- Targets scanned: `0xB03F9`, `0x282C0FE4`, `0xB0164`, `0x282C0590`, `0xC0230`, `0x283008C0`, `0x28300830`, `0x283008D0`.
- Results:
  - `core1_l2.bin` (1,048,576 B): **0 hits**
  - `core2_l2.bin` (1,048,576 B): **0 hits**
  - `core2_sram.bin` (4,194,304 B): **0 hits**
  - `core1_sram.bin` (4,194,304 B): **1 hit** (`0xB0164` at byte offset `0x2C0588`, i.e., `DM(0xB0162)` pointer)
- The PNO → FX transfer carrying `DM(0xB03F9)` into FX core 1 `DM(0xC0230)` remains **unfound**.

---

## 3. Reproduce commands & observed output

Raw firmware images are git-ignored (D20, D128), so `tools/tests/test_oq21_oq36_check.py` exercises the parser logic on synthetic in-memory fixtures. The binary claims above were verified locally with:

```powershell
uv run python -I tools/oq21_oq36_check.py C:\dev\nord-stage-4-emulator\target\fw_unpacked\bank0_CODE.bin --v168 C:\dev\nord-stage-4-emulator\target\fw168\unpacked\bank0_CODE.bin --pno-dir C:\dev\nord-stage-4-emulator\target\PNO
```

Observed output:

```text
biquad table: offset=0x2f730c end=0x2f970c size=9216 finite=True
  row -1 minmax: (-2.739971160888672, 28.0)
  row 18 minmax: (0.10000000149011612, 10.0)
  i=0 A : g1/g0=1.9282 g2/g0=0.5225
  i=0 B : g1/g0=1.9418 g2/g0=0.5207
  i=0 A': g1/g0=1.9378 g2/g0=0.5190
  i=0 B': g1/g0=1.9966 g2/g0=0.5004
  i=0 C : g1/g0=0.9930 g2/g0=1.0036
  i=0 C': g1/g0=1.0000 g2/g0=1.0000
  lit 0xc02f730c: 1 hits ['0xc01bf094']
  lit 0xc02f750c: 0 hits []
  lit 0xc02f770c: 0 hits []
  lit 0xc02f7f0c: 0 hits []
  lit 0xc02f8b0c: 0 hits []
  lit 0xc02ae5b4: 0 hits []
  lit 0xc01be108: 1 hits ['0xc01eebbc']
stage gain table: offset=0x2ae5b4 size=76 i0=0.251189 i12=1.000000 i18=1.995262 max_abs_err=9.238e-07
v1.68 biquad match: 0x2f76ac (delta +0x3a0)
v1.68 stage gain match: 0x2ae91c (delta +0x368)
pno core1_l2.bin: 0 hits []
pno core2_l2.bin: 0 hits []
pno core1_sram.bin: 1 hits [('0xb0164', '0x2c0588')]
pno core2_sram.bin: 0 hits []
```

```powershell
uv run python -I tools/arm_pump_clock.py live C:\dev\nord-stage-4-emulator\target\PNO\core1_sram.bin C:\dev\nord-stage-4-emulator\target\release\sharc-live.exe
```

Observed output:

```text
R1 0x7f step/pass 0.0 model 0
R1 0x80 step/pass 0.0 model 0
R1 0x17f step/pass 1.0 model 1
R1 0x180 step/pass 1.0 model 1
R1 0x200 step/pass 2.0 model 2
R1 0x32bc1c step/pass 12988.0 model 12988
R1 0x3051a1 step/pass 12369.0 model 12369
R1 0x50880d step/pass 20616.0 model 20616
R1 0xc1468 step/pass 3092.0 model 3092
```

---

## Implications

- **OQ21** narrows: the `0x2F730C` biquad table layout (`3×6×128 f32`, 9,216 B), its sole literal-pool user (`0xC01BF094` inside `0xC01BE108`), its `[r0 + 0x1C8]` group selector, its linear interpolation loop, and the v1.68 offsets for both tables (`0x2F76AC`, `0x2AE91C`) are now `VERIFIED`. The part command consumer, the meaning/caller of `0xC01BE108` (`0xC01EEBBC`), and the consumer of `0x2AE5B4` stay open.
- **OQ36** narrows slightly: v1.68 ARM bindings and the negative static PNO descriptor scan are now recorded; the runtime PNO → FX SPORT/DMA transfer to `DM(0xC0230)` remains the main open link.

## Follow-ups

1. Trace `0xC01EEBBC` (sole literal-pool reference to `0xC01BE108`) to identify which parameter drives `[r0 + 0x1C8]` and `idx`. (2026-12-22: the sends go to PNO core 2 and ORG cores, not to the FX chip, [fx-eq-words](fx-eq-words.md) s5.)
2. Identify the part command consumer draining `[part + 0xC8]` for FX enable/disable IDs and the consumer of `0x2AE5B4`.
3. Inspect SPORT/DMA registers configured at runtime in `sharc-live` (PNO TX / FX RX) to resolve the `DM(0xB03F9) -> DM(0xC0230)` transfer (OQ36).
4. Re-run `tools/arm_pump_clock.py` under `NS4_LLE_BOOT_POOLS=1` (D312) and test a runtime tempo edit.
