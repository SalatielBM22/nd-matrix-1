# OQ36 Resolved: How the PUMP Master Clock Word Reaches FX Core 1 `DM(0xC0230)` (D353)

- **Checked:** 2026-12-20
- **Sources (local, read-only, never committed):**
  - `target/DSP/dsp_image_1_PNO.bin` (L2 descriptors at `0x20004000`)
  - `target/DSP/dsp_image_0_FX.bin` (L2 descriptors at `0x20004000`)
  - `target/DSP/dsp_image_2_ORG.bin` (L2 descriptors at `0x20004000`)
  - `target/PNO/core1_sram.bin` (flat SRAM; PNO core 1 listing `0x242368..0x2423CE` via `sharc-disasm.exe`, live 3-pass trace via `sharc-live.exe --pno`)
  - Tools: `tools/oq36_pno_fx_transfer.py` (with unit tests `tools/tests/test_oq36_pno_fx_transfer.py`)
  - Builds on [pump-clock-writer](pump-clock-writer.md) (D316), [pump-dsp-source](pump-dsp-source.md) (D152), [oq21-oq36-verification](oq21-oq36-verification.md) (D344), [lle-fx-stage-install](lle-fx-stage-install.md).
  - No firmware bytes or disassembly are included in this note.
- **Question:** How does the PNO core 1 Master Clock position word reach FX core 1 `DM(0xC0230)` (the word FX core 1 copies to `DM(0xC0C70)` for PUMP `c[-29]`)?

---

## 1. Short answer

**It is NOT `DM(0xB03F9)` that transfers to FX.** `DM(0xB03F9)` / `DM(0xB03FB)` are local copies written at `0x2423BE..0x2423CE` inside PNO core 1 (which is why the static PNO descriptor scan in [oq21-oq36-verification](oq21-oq36-verification.md) found 0 hits for `0xB03F9`).

Instead, **PNO core 1 writes accumulator word 0 (`R3`) directly into PNO core 2's SPORT transmit buffer via the SHARC+ multiprocessor alias window (`0x0A2Bxxxx` / `0x0A2Cxxxx`)**, and the paired **2D SPORT DMA descriptors** between PNO core 2 and FX deliver that word straight into **FX core 1 `DM(0xC0230)`** (ping-pong `DM(0xB00B0)`) and **FX core 2 `DM(0xC0230)`** (ping-pong `DM(0xB00B0)`):

| Step | Location / Descriptor | Mapping | Tag |
|---|---|---|---|
| 1. Accumulator write | PNO core 1 `0x242368..0x2423B6` | `R3` (word `DM(0xB0164)`) is stored via `I5 = DM(0xB015C)` and `I6 = DM(0xB015E)` (plus `I4 = DM(0xB015A)` for ORG) and saved in `DM(0xB0164)` / `DM(0xB016C)` (then locally copied to `DM(0xB03F9)` / `DM(0xB03FB)`). | VERIFIED (disassembly + live trace) |
| 2. MP alias -> PNO core 2 | `DM(0xB015C)` = `0x0A2B0024` / `0x0A2C0024`; `DM(0xB015E)` = `0x0A2B004C` / `0x0A2C004C` | `mp_word * 4` = byte `0x28AC0090` / `0x28B00090` (PNO core 2 `DM(0xB0024)` / `DM(0xC0024)`) and `0x28AC0130` / `0x28B00130` (PNO core 2 `DM(0xB004C)` / `DM(0xC004C)`). | VERIFIED (init dump + 3-pass `sharc-live`) |
| 3. PNO core 2 2D TX | L2 `0x200040C8` / `0x200040E4` (`cfg=0x04A64225`, `x=2`, `xmod=0xA0`, `y=40`, `ymod=-0x9C`) | `DM(0xB0024)` / `DM(0xC0024)` is `(x=0, y=36)`. `DM(0xB004C)` / `DM(0xC004C)` is `(x=1, y=36)`. | VERIFIED (`oq36_pno_fx_transfer.py`) |
| 4. FX 2D RX | L2 `0x20004138` / `0x20004154` (`addr=0x28300830` / `0x282C0230`, `cfg=0x04064223`, `x=2`, `xmod=0x800000`, `y=40`, `ymod=-0x7FFFFC`) | `(x=0, y=36)` lands at **FX core 1 `DM(0xC0230)`** (`0x283008C0`) / **`DM(0xB00B0)`** (`0x282C02C0`). `(x=1, y=36)` lands at **FX core 2 `DM(0xC0230)`** (`0x28B008C0`) / **`DM(0xB00B0)`** (`0x28AC02C0`). | VERIFIED (`oq36_pno_fx_transfer.py`) |
| 5. FX copy to PUMP | FX core 1 `0x1212F2..0x12130A`, `0x1213FB..0x121405` ([pump-dsp-source](pump-dsp-source.md)) | `DM(0xC0453)` = strip base + `0x74` (`0xC01BC + 0x74 = 0xC0230`, or `0xB003C + 0x74 = 0xB00B0`), copied to `DM(0xC0C70)` for PUMP `c[-29]`. | VERIFIED ([pump-dsp-source](pump-dsp-source.md)) |

### Bonus verified link: PNO → ORG

`I4 = DM(0xB015A)` holds `0x0A2B00DA` / `0x0A2C00DA` → byte `0x28AC0368` / `0x28B00368` (PNO core 2 `DM(0xB00DA)` / `DM(0xC00DA)`), which is word `18` (`0x12`) of the 20-word PNO → ORG linear TX descriptors (`0x20004050` / `0x20004078`, `x=20`) paired with ORG's 20-word RX descriptors (`0x20004110` / `0x20004138`, `ORG c1/c2 DM(0xB00DA)` / `DM(0xC00DA)`).

---

## 2. Ping-pong verification (live `sharc-live --pno`)

Across 3 consecutive passes, PNO core 1 toggles `DM(0xB0159..0xB015E)` between `0x0A2Bxxxx` (half 0) and `0x0A2Cxxxx` (half 1) while advancing the accumulator by `0x0A45` (the image default step `0xA4500 >> 8 = 2629`):

- **Pass 1:** `DM(0xB0159..0xB015E)` = `a2b00c8 a2b00da a2b0018 a2b0024 a2b0040 a2b004c`, `DM(0xB0164)` = `0xA45`, `DM(0xB03F9)` = `0xA45`.
- **Pass 2:** `DM(0xB0159..0xB015E)` = `a2c00c8 a2c00da a2c0018 a2c0024 a2c0040 a2c004c`, `DM(0xB0164)` = `0x148A`, `DM(0xB03F9)` = `0x148A`.
- **Pass 3:** `DM(0xB0159..0xB015E)` = `a2b00c8 a2b00da a2b0018 a2b0024 a2b0040 a2b004c`, `DM(0xB0164)` = `0x1ECF`, `DM(0xB03F9)` = `0x1ECF`.

---

## 3. Candidates excluded

| Candidate | Why excluded |
|---|---|
| DMA descriptor targeting `DM(0xB03F9)` | `DM(0xB03F9)` / `DM(0xB03FB)` are local copies written after the `I4/I5/I6` MP-alias stores (`0x2423BE..0x2423CE`); static scan of all 4 PNO images found 0 hits ([oq21-oq36-verification](oq21-oq36-verification.md) s2.3). |
| ARM copy routine into FX | Not used for FX; the ARM only sends tempo `R1` to PNO core 1 `DM(0xB016E)` at load (`0xC023D7B4`, v1.68 `0xC023DB1C`) and reads `DM(0xB0164)` for the arp (`0xC023DE74`). |
| Harness `--master-clock` / `Hook::DspReadWord` (D341) | Models the ARM-side read `0xC0011B60` of PNO core 1 `DM(0xB0164)` into `DspReturn` for the arp, not the PNO → FX SPORT transfer. |

---

## 4. Reproduce commands & observed output

```powershell
uv run python -I tools/oq36_pno_fx_transfer.py `
  --pno C:\dev\nord-stage-4-emulator\target\DSP\dsp_image_1_PNO.bin `
  --fx C:\dev\nord-stage-4-emulator\target\DSP\dsp_image_0_FX.bin `
  --org C:\dev\nord-stage-4-emulator\target\DSP\dsp_image_2_ORG.bin `
  --pno-core1 C:\dev\nord-stage-4-emulator\target\PNO\core1_sram.bin
```

Key lines of observed output:

```text
PNO 2D TX descriptors: 2
  @0x200040c8 addr=0x28ac0000 cfg=0x4a64225 x=2 xmod=0xa0 y=40 ymod=-0x9c
  @0x200040e4 addr=0x28b00000 cfg=0x4a64225 x=2 xmod=0xa0 y=40 ymod=-0x9c
FX 2D RX descriptors (block 2): 2
  @0x20004138 addr=0x28300830 cfg=0x4064223 x=2 xmod=0x800000 y=40 ymod=-0x7ffffc
  @0x20004154 addr=0x282c0230 cfg=0x4064223 x=2 xmod=0x800000 y=40 ymod=-0x7ffffc
FX strip clock offsets: ['0xc01bc+0x74=0xc0230', '0xb003c+0x74=0xb00b0']
DM(0xb015c):
  mp=0x0a2b0024 -> byte=0x28ac0090 (PNO c2 DM(0xb0024))
    PNO TX 2D @0x200040c8 (half 0): x=0 y=36
    FX  RX 2D @0x20004138 (half 0): x=0 y=36 -> byte=0x283008c0 (FX c1 DM(0xc0230))
  mp=0x0a2c0024 -> byte=0x28b00090 (PNO c2 DM(0xc0024))
    PNO TX 2D @0x200040e4 (half 1): x=0 y=36
    FX  RX 2D @0x20004154 (half 1): x=0 y=36 -> byte=0x282c02c0 (FX c1 DM(0xb00b0))
DM(0xb015e):
  mp=0x0a2b004c -> byte=0x28ac0130 (PNO c2 DM(0xb004c))
    PNO TX 2D @0x200040c8 (half 0): x=1 y=36
    FX  RX 2D @0x20004138 (half 0): x=1 y=36 -> byte=0x28b008c0 (FX c2 DM(0xc0230))
  mp=0x0a2c004c -> byte=0x28b00130 (PNO c2 DM(0xc004c))
    PNO TX 2D @0x200040e4 (half 1): x=1 y=36
    FX  RX 2D @0x20004154 (half 1): x=1 y=36 -> byte=0x28ac02c0 (FX c2 DM(0xb00b0))
```

```powershell
"P 1`nD 0xb0159 6`nD 0xb0164 4`nD 0xb03f9 3`nP 1`nD 0xb0159 6`nD 0xb0164 4`nD 0xb03f9 3`nP 1`nD 0xb0159 6`nD 0xb0164 4`nD 0xb03f9 3`nQ`n" |
  C:\dev\nord-stage-4-emulator\target\release\sharc-live.exe C:\dev\nord-stage-4-emulator\target\PNO\core1_sram.bin --pno
```

---

## Remaining OQ36 follow-ups

The PNO → FX transfer link is **closed**. Remaining minor OQ36 items from [pump-clock-writer](pump-clock-writer.md) are:
1. Runtime tempo edit (does the ARM resend `R1` to `DM(0xB016E)`?).
2. Role of the second accumulator (`DM(0xB0168)` / `DM(0xB016F)`).
3. Optional LLE verification run with `NS4_LLE_BOOT_POOLS=1` (D312).
4. Optional modeling of the ping-pong `pno2:b0000/c0000 -> fx1/fx2` 2D descriptor transfer in `nord-lle` (existing `NS4_LLE_CORE_ALIAS=pno1:pno2` + `NS4_LLE_STRIP_TX` already cover one half at a time).

---

## 5. SPORT DMA model check (D364, 2026-12-21)

`crates/nord-sharc/src/core/periph/sport.rs` (opt-in) runs the descriptors of section 1 on the model: the PNO core 2 transmit descriptor (`cfg 0x04A64225`, `x=2`, `xmod=0xA0`, `y=40`, `ymod=-0x9C`) reads the words `DM(b + y)` and `DM(b + 40 + y)` interleaved (80 words per unit, `the_d353_transmit_descriptor_sends_two_interleaved_40_word_blocks_per_clock`), and the FX receive descriptor (`cfg 0x04064223`, `xmod=0x800000`, `ymod=-0x7FFFFC`) writes the even words to the own core's `DM(0xC020C + y)` and the odd words to the other core's window (`the_d353_receive_descriptor_splits_words_between_the_two_fx_cores`). Descriptor values are the ones recorded above; the data are synthetic. Not done: the two chips wired together in the LLE engine, and the run on the real PNO and FX images (local bank needed).
