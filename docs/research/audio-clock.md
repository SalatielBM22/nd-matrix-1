# Research: the audio clock from the PLL, SPORT and CGU writes of the firmware (frame rate, core clocks, pass period)

- **Checked:** 2026-11-28
- **Sources (local, never committed):** the OS updates v1.66 and v1.68 (`.reference/`, unpacked as in `AGENTS.md` "Local reference data": `target/fw_unpacked`, `target/fw_unpacked168`), their DSP images (`python tools/ns4_dsp_images.py`, `python tools/ns4_dsp_ldr.py --sram`, `python tools/ns4_dsp_raw.py --kernel`), `sharc-sys --census`, `sharc-disasm`, `sharc-run --isa --watch`. **Public:** the ADSP-21483/21486/21487/21488/21489 datasheet, Rev. B, March 2013 (read from a distributor copy: Table 20 "Clock Input", Figure 4 "Core Clock and System Clock Relationship to CLKIN", Table "Ordering Guide"); Analog Devices EE-290 "Managing the Core PLL on SHARC Processors", Rev. 5 (equations 1 to 3, `initPLL_2148x` parameters). Not available: the Nord service manual (not in the repository), the ADSP-214xx and ADSP-2157x hardware references (analog.com refused the session proxy), any converter datasheet (the DAC part is not read from the firmware: [hardware-architecture](hardware-architecture.md) says PCM1791A, [hardware-and-dac-analysis](hardware-and-dac-analysis.md) says CS4392). Earlier notes: [dsp-frame-rate](dsp-frame-rate.md), [arm-tick-timers](arm-tick-timers.md), [org-system-run](org-system-run.md), [sharc-audio-bus](sharc-audio-bus.md), [sharc-lle-realtime](sharc-lle-realtime.md).
- **Question:** What in the firmware fixes the DSP frame rate, the SHARC core clocks and the pass period, and does the assumed real-time budget (43,402.34 Hz, 2 frames per pass, 46.08 us) hold?

Tags follow `.agents/rules/provenance-in-code.md`: **VERIFIED** = reproduced by the command shown, **EMPIRICAL** = read from a listing or run once, **ASSUMED** = reading or placeholder.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Frame rate `F` | **43,402.34375 Hz = 44,444,000 / 1024** stays. The ARM image of v1.66 and v1.68 holds it as the float32 `0x47298A58` in three pool words each (v1.68: `0xC01BF404`, `0xC02221C4`, `0xC027AA28`). No integer or float clock constant (44.444 MHz, 22.222 MHz, 400 MHz, 24.576 MHz, ... 16 candidates) is in the ARM image besides the 24 MHz timer clock | VERIFIED (`python tools/audio_clock.py arm`), as the rate the firmware was written for |
| What programs the audio clock | **No write sets a sample rate.** No SPORT of FX, PNO or ORG has a divider word, the SPORT control words of SMP leave clock and sync external, and the images program only their own core PLL. Not decoded: the DAI/PCG writes of SMP and SY1SY2 and any converter set-up over SPI1 (sections 4 and 6) | VERIFIED (census) for the SPORT dividers, rest open |
| ADSP-2148x PLL (SY1SY2, SMP) | The boot kernel (byte identical in both images and in v1.66 and v1.68) writes `PMCTL` six times and ends with **`PLLM = 18`**, `0x40212`, after two 4,096 cycle lock waits | VERIFIED (`python tools/audio_clock.py pll`) |
| ADSP-2148x core clock | `fCCLK = 2 * PLLM * fINPUT / PLLD` with `fVCO = 2 * PLLM * fINPUT <= 800 MHz` (400 MHz grade) gives `fINPUT <= 22.2222 MHz`. At `fINPUT = 512 F = 22.222 MHz` and `PLLD = 2`: **399.996 MHz = 9,216 cycles per frame** | formulas VERIFIED (datasheet, EE-290), `PLLD = 2` and `INDIV = 0` VERIFIED (`def21489.h` bit table, section 3), the input frequency ASSUMED |
| ADSP-2157x core clock | `CGU0_CTL = 0x1400` (`MSEL = 20`) in all six core images: `CCLK = 20 * CLKIN`; at `CLKIN = 22.222 MHz`: 444.44 MHz = 10,240 cycles per frame | `MSEL` VERIFIED (`python tools/audio_clock.py cgu`), `CLKIN` ASSUMED |
| Frames per pass | **2** for PNO core 1 (output pairs `[L0 R0 L1 R1]`, P4I start). Not decided by the SPORT DMA descriptors alone (section 4). ORG Core2 produces no audio, so 2 stays ASSUMED for it | VERIFIED for PNO core 1 ([pno-full-pass](pno-full-pass.md) s1), ASSUMED elsewhere |
| Pass period | `2 / F = 46.0805 us`. The **46.08 us** of every earlier note is the same number rounded: `2 * 9,216 cycles / 400 MHz`, 10 ppm (0.017 cent) shorter | VERIFIED arithmetic |
| Interrupt and timer periods | The ARM timer is 24 MHz / 1000 = 24 kHz (0.9042 pass per tick, `crates/nord-lle/src/clock.rs`, unchanged). PNO, ORG and FX Core1 load the core timer with `TCOUNT = 0x2400 = 9,216` in every pass (section 5) | VERIFIED (listing), role ASSUMED |
| Oscillator | Not in the firmware. 44.444 MHz (ARM design value) against an exact 400 / 9 MHz differs by 10 ppm, below any crystal tolerance, so the budget cannot tell them apart | ASSUMED |
| Verdict | **The assumed clock stands, within 10 ppm. No consumer changes value** (`BUDGET_CYCLES` 207,360, printed budgets 46.08 us). One stale 48 kHz constant in two ignored benchmarks changes (section 7) | VERIFIED |

## 2. Method

```bash
python tools/audio_clock.py arm  target/fw_unpacked168/bank0_CODE.bin     # and target/fw_unpacked (v1.66)
python tools/audio_clock.py pll  DSP/dsp_image_3_SY1SY2.bin DSP/dsp_image_4_SMP.bin
python tools/audio_clock.py cgu  FX/core1_sram.bin FX/core2_sram.bin PNO/core1_sram.bin PNO/core2_sram.bin ORG/core1_sram.bin ORG/core2_sram.bin
python tools/audio_clock.py chain
```

`DSP/` is `python tools/ns4_dsp_images.py target/fw_unpacked168/bank0_CODE.bin --out DSP`, `FX/`, `PNO/`, `ORG/` the output of `python tools/ns4_dsp_ldr.py DSP/dsp_image_N_X.bin --sram X`. The five DSP images of v1.66 and v1.68 are byte identical (`cmp`), so every DSP result holds for both; the ARM image moved (D257) but the literal scan does not depend on addresses.

## 3. ADSP-2148x PLL (SY1SY2 and SMP): the boot kernel

The first `0x600` bytes of both images are the same ADI SPI-slave boot kernel ([sharc-sy1sy2-smp](sharc-sy1sy2-smp.md) s3). Its reset path (`CALL 0x8C091 (DB)`) programs `PMCTL` (`DM(0x2000)`) before anything else. Replay (`audio_clock.py pll`; each step is `USTAT3 = DM(PMCTL)`, `BIT CLR`, `BIT SET`, `DM(PMCTL) = USTAT3`, then a `DO ... LCNTR = n` wait loop; the ISA listing is from `sharc-run --isa`):

| Write | `BIT CLR` / `BIT SET` | `PMCTL` after | Wait after (CCLK cycles) |
|---:|---|---|---:|
| 0 | `0xC0` / `0x240` | `0x240` | 16 |
| 1 | `0x200` / `0x8100` | `0x8140` | 4,096 |
| 2 | `0x8000` / none | `0x140` | 16 |
| 3 | `0x13F` / `0x8012` | `0x8052` | 4,096 |
| 4 | `0x8000` / none | `0x52` | 16 |
| 5 | `0x1C00C0` / `0x40200` | `0x40212` | 16 |

(Values start from `PMCTL = 0` in the replay; the bits the block never touches, everything outside `0x1C83FF`, keep their reset value.)

| Field | Reading | Tag |
|---|---|---|
| `PLLM` = `PMCTL[5:0]` = **18** | the step with the 4,096 cycle lock wait clears `0x3F` and sets `0x12`; EE-290 gives the multiplier as "0 to 64" | VERIFIED value, field position EMPIRICAL |
| bit 15 = `PLLBP` | set for each 4,096 cycle lock wait (writes 1 and 3) and cleared right after: `PLLBP` "PLL bypass mode indication" of the `PMCTL` block of CCES `def21489.h` (the sequence puts the PLL in bypass while it changes, as EE-290 describes) | VERIFIED (bit name, `def21489.h`; the lock-wait reading follows the code) |
| bits 7:6 = `PLLD` | bit 6 is `PLLD4` (`PLLD2 = 0`, `PLLD4 = bit 6`, `PLLD8 = bit 7`, `PLLD16 = bits 7:6`); set while the PLL locks (writes 0 to 4) and cleared by the last write (`0x1C00C0` clears bits 7:6): **`PLLD = 2`** at the end. (An earlier reading called bit 6 the bypass bit: wrong, `PLLBP` is bit 15) | VERIFIED (`def21489.h`) |
| bits 20:18 = `SDCKR` | the last write sets bit 18 = `SDCKR2_5` (2.5:1 `CK` to `SDCLK`; `SDCKR2` 0, `SDCKR3` bit 19, `SDCKR3_5` bits 19:18, `SDCKR4` bit 20). At 400 MHz that is SDCLK 160 MHz, inside the 166 MHz limit of the datasheet | VERIFIED (`def21489.h`) |
| bit 9 = `DIVEN`, bit 8 = `INDIV` | `DIVEN` ("enable PLL divisor", `0x200`) is set in write 0, cleared in write 1 and set by the last write; `INDIV` ("input divider", `0x100`) is set in write 1 and cleared by write 3 (`0x13F` clears bits 5:0 and 8): **`INDIV = 0`** at the end, so `fINPUT = CLKIN` | VERIFIED (`def21489.h`) |

**What the data allow without the bit table.** The datasheet (Rev. B, Table 20, Figure 4) gives `fVCO = 2 * PLLM * fINPUT`, `fCCLK = fVCO / PLLD` with `PLLD` in 2, 4, 8, 16 (2 at reset), `fINPUT = CLKIN` or `CLKIN / 2` (`INDIV`), `fVCO` 200 to 800 MHz and `tCCLK >= 2.5 ns` for the 400 MHz grade (the ordering guide lists `ADSP-21489KSWZ-4B` at 400 MHz, 5 Mbit, 176 leads: the marking read on the Nord Piano 4 board, [hardware-architecture](hardware-architecture.md); the `-5B` 450 MHz grade allows `fVCO` up to 900 MHz, `fINPUT <= 25 MHz` for `PLLM = 18`; the grade of the Stage 4 chips is not read).

- `PLLM = 18` and `fVCO <= 800 MHz` give **`fINPUT <= 22.2222 MHz`**, whatever `CLKIN` and `INDIV` are (`pll2148x_max_finput_hz(18)`).
- With `PLLD = 2`: `fCCLK = 18 * fINPUT <= 400 MHz`. With `PLLD >= 4`: at most 200 MHz.
- The ARM's design master clock is 44.444 MHz. Straight into the PLL it would give `fVCO = 1,600 MHz`. With `INDIV = 0` (VERIFIED, section 3) the PLL input is `CLKIN` itself, so the oscillator on `CLKIN` is about 22.222 MHz, not 44.444 MHz divided by 2 (that alternative needs `INDIV = 1`, which the last write clears). `18 * 22.222 MHz = 399.996 MHz`, the 400 MHz grade, which is the natural reason for a multiplier of 18. `fINPUT` is within 10 ppm of the largest value `PLLM = 18` allows.

With the bit table read (`def21489.h`, 2026-11-29): **VERIFIED: `PLLD = 2`, `INDIV = 0`, `PLLM = 18`, `fCCLK = 18 * CLKIN`**. **ASSUMED: `CLKIN = fINPUT = 22.222 MHz`, so `fCCLK = 399.996 MHz = 9,216 F`** (the 400 MHz bound and the 10 ppm fit support it). A measurement of the CLKOUT/CCLK of a SY1SY2 or SMP chip would settle the oscillator.

## 4. ADSP-2157x chips (FX, PNO, ORG): CGU and SPORT

`sharc-sys --pno --census` and a scan of the six flat images (`audio_clock.py cgu`):

| Register (address) | Written value | Tag |
|---|---|---|
| `CGU0_CTL` (`0x3108D000`) | `0x1400` in FX, PNO and ORG, both cores (`BIT SET USTAT1 0x1400` right before the store): `MSEL = CTL[14:8] = 20`, `DF = 0` | VERIFIED value; field layout VERIFIED ([cces-block-header-check](cces-block-header-check.md): `BITP_CGU_CTL_MSEL 8`, mask `0x7F00`, `DF` bit 0) |
| `CGU0_DIV` (`0x3108D00C`) | read-modify-write, last write `0x4241`: `CSEL = 1` (`CCLK = VCO`), `SYSSEL = 2`, `S0SEL = 2` | EMPIRICAL (oracle reset value); field layout VERIFIED (`CSEL` [4:0], `S0SEL` [7:5], `SYSSEL` [12:8], `S1SEL` [15:13], `UPDT`/`ALGN` clear in `0x4241`); `S1SEL = 2` too; the divide semantics (`CCLK = VCO / CSEL`) stay ASSUMED |
| `SPORT0..3` control (`0x31002000`, `+0x80` for half B, `0x31002100`, `0x31002200`, `0x31002300`) | `0x020821F1` / `0x010821F1` / `0x000821F1` / `0x030821F1`, never a divider word (the `+0x04` register of each block is not in the census) | VERIFIED (census), no divider: clock and sync external |
| `SPORTx` `+0x08`, `+0x0C` | `0x1311`, `0x000FFFFF` in every block | VERIFIED value; reading ASSUMED: multichannel on, 20 enabled slots |
| SMP, SY1SY2 | `DM(0xC00) = 0x020C21F0`, `DM(0xC05) = 0xFFFFF` (`0x3829C4..0x3829DC`): same 20-slot mask, internal clock and sync bits clear | VERIFIED value, reading ASSUMED |

So no SPORT of any image divides a clock itself: the bit clock and frame sync come in on the SPORT pins. They are produced either by a board clock source or by the precision clock generators of the 2148x chips: SMP and SY1SY2 write the DAI/SRU/PCG registers (`DM(0x2430)`, `0x2450`, `0x2461`, `0x2478`, `0x2479`; SMP set-up routine `0x382844..0x382AF6`, SY1SY2 also `0x2460`, `0x2462`), which was **not decoded** at the time and is decoded in [sharc-sru-routes](sharc-sru-routes.md) (pin inputs, no PCG). A frame of 20 slots of 32 bits is 640 bit clocks, 27.8 MHz at `F`, above a 22.222 MHz input, so that clock is not a plain division of the oscillator either way. The only clock quantities the images fix are their own core clocks.

CCLK of an ADSP-2157x is `CLKIN * 20`. If those chips share the 22.222 MHz input, `CCLK = 444.44 MHz = 10,240 F`. **ASSUMED** (the chips' `CLKIN` is nowhere in the firmware).

**DMA descriptors of PNO core 1** (L2 `0x20004000..0x20004128`, read by hand from `core1_l2.bin`, field layout ASSUMED): five descriptor lists that move 40, 80, 20, 40 words and one 2D list of `XCNT 2 * YCNT 40 = 80` words per work unit; the pass ISR clears the status of the 2D one (`DM(0x31022330) = 1`, once per pass). With 20 slots per frame these are 2, 4, 1, 2, 4 frames per work unit, so the descriptors **do not by themselves decide** the frames per pass of a chip; the data path does (PNO core 1 fills six output sets of three four-word pairs per pass, two frames, [pno-full-pass](pno-full-pass.md) s1). A model that raises the pass interrupt from these descriptors would turn the 2 into a VERIFIED value for the other chips; it is not built.

## 5. The core timer in the images

`TPERIOD = 0xFFFFFFFF` once at boot (PNO core 1 `0x240782`) and `TCOUNT = 0x2400` inside the pass routine, followed by `BIT SET MODE2 0x20` (`TIMEN`) in PNO core 1 (`0x242240`); the same `TCOUNT` store is in PNO core 2 (`0x24BCC2`), ORG core 1 (`0x24BCEE`) and FX core 1 (`0x24261A`) (`sharc-disasm` of the flat images, code range `0x240000..0x2A0000`). No read of `TCOUNT` appears in PNO core 1. `0x2400` is **9,216, exactly the ADSP-2148x CCLK cycles of one frame** at 399.996 MHz, not the 10,240 of the 2157x at 444.44 MHz where the images run; the value looks inherited from code written for the 2148x chips. PNO core 1 needs 7,891 steps per pass and ORG Core2 6,377, so at one cycle per step (ASSUMED by `core/timer.rs`) neither pass reaches 9,216 cycles. The timer model of `nord-sharc` (`TPERIOD + 1` cycles between expiries) is unchanged and needs nothing from this note. Role of the timer: ASSUMED (an overrun guard).

## 6. ARM side

- **24 MHz** (`0x016E3600`) is the only clock integer in the ARM image: three pool words (v1.68 `0xC0050370`, `0xC00698F4`, `0xC029EE84`), the timer divisor of the 24 kHz tick ([arm-tick-timers](arm-tick-timers.md), D130). The board's 24 MHz input stays ASSUMED.
- The ARM image holds the AM1705 peripheral literals of its board support code (PLL0 `0x01C11000` at `0xC0067170` and `0xC006D20C`, PSC0, PSC1, SYSCFG0, SPI0, SPI1, I2C0, GPIO, UART1, UART2); `bank1` holds PLL0 and the 24 MHz constant too. A scan for McASP (`0x01D00000`) finds no base literal. **Not traced:** the SPI1 and PLL0 users, so a codec configured over SPI1 is not excluded; the converters' `MCLK / fs` ratio (the 512 above) is therefore ASSUMED, not read.
- **The ARM does not hold `MASTER` as a number**: it holds `F` and `F / 2`, `2 F` only. `44.444 MHz` is the reading `F * 1024`.

## 7. Comparison and consumers

| Assumed before | Derived now | Where it lived | Change |
|---|---|---|---|
| `F = 43,402.34375` ASSUMED | same, VERIFIED as the firmware's rate, oscillator ASSUMED within 10 ppm | `runner/system.rs` `FRAME_RATE`, `nord-tools` bins, `leslie_probe::FS_DSP` | none (one definition, `audio_clock::FRAME_RATE_HZ`) |
| 2 frames per pass ASSUMED | VERIFIED for PNO core 1, ASSUMED elsewhere | `runner/system.rs` `FRAMES_PER_PASS` | none |
| 46.08 us | 46.0805 us exact, 46.08 us the rounded quote | `pass_period_s` users, `lle_sharc_bench` budget (`{:.2}` prints 46.08) | none at printed precision |
| 207,360 host cycles (4.5 GHz ASSUMED) | same, from `PASS_PERIOD_NOMINAL_S` | `uop_report::model::BUDGET_CYCLES` | none (the exact period would add 2 cycles) |
| 128 frames = 2.667 ms (48 kHz) | 2.949 ms at `F` | `core/jit_diff.rs` `RT_BUDGET_MS`, two `#[ignore]` benchmarks | **printed "x RT" of those two benchmarks rises by 10.6 %** (budget grew); no assertion involved |
| passes per ARM tick `1,388,875 / 1,536,000` | the same ratio; new test ties it to the module | `nord-lle/src/clock.rs` | none |

Not changed, listed so nobody reads them as derived: `--rate` defaults of 48,000 for the WAV header in `sharc-sys`, `sharc-org`, `sharc-pass` and `sharc-ref` (the header rate only; the samples are at `F`, so such a file plays 10.6 % fast), the `nord-core` constants (`FIRMWARE_FRAME_RATE_HZ`, `farfisa_wheels::DSP_FRAME_RATE = 43,402.6`, which is 6 ppm above `F`, `fx_live_native::FRAME_RATE`, `fx_cases::FS`), and `hardware-architecture.md` s3.3 (24.576 MHz, already corrected there).

## Implications

- The real-time numbers of [org-system-run](org-system-run.md), [sharc-lle-realtime](sharc-lle-realtime.md) and the LLE epic keep their values: `F`, 2 frames per pass and 46.08 us are now VERIFIED against the firmware (PNO core 1) or bounded to 10 ppm, not ASSUMED. The hardware cycles per pass are new: **18,432 on the 2148x chips, 20,480 on the 2157x chips** if they share the input. ORG Core2 (6,377 steps) and PNO core 1 (7,891) are 2157x chips and use 31 % and 39 % of 20,480 cycles at one cycle per step (35 % and 43 % of 18,432). That ratio is a plausibility check on the cycle model, not a measurement.
- The oscillator and the converters' ratio are the only inputs of the chain that no firmware byte fixes. Everything built on `F` (pitch, delay words, SY fade knee) is already tied to the ARM's value, which is what the board runs at to the extent the ARM and DSP designs agree.
- `docs/research/hardware-architecture.md` s3.3 (24.576 MHz, 48 kHz) stays wrong; `sharc-lle-realtime.md` was titled "at 48 kHz" while its numbers use 46.08 us.

## Follow-ups

1. Read the `PMCTL` bit table (`PLLD`, `INDIV`, `SDCKR`, `DIVEN` positions) from `def21489.h`; then `PLLD` and `INDIV` move from ASSUMED to VERIFIED, and `CCLK_2148X_HZ` follows.
2. Trace the SPI1 users and the DAI/SRU setup of SMP (`0x382844..0x382AF6`) to see which pin supplies the SPORT clock and frame sync, and whether a converter is configured by software.
3. Read the board: crystal markings (service manual `MainBoard B vers 1.41`, photos) for the oscillator and the converter ratio; or a held tone in a hardware clip for `F` to 0.1 cent (audit row A05, bean `ns4-lla5`).
4. A SPORT/DMA model for the pass interrupt (descriptor `XCNT * YCNT` against the slot count) to turn "2 frames per pass" into a VERIFIED value for ORG Core2, SY and SMP.
5. Retire the stale 48 kHz WAV-header defaults of the `sharc-*` tools (they change output files, so they need their own decision).

## Boot kernel origin (2026-11-29)

The SY1SY2 and SMP boot kernel is the ADI `489_spi` loader kernel shipped in CCES 2.12.1 (`SHARC/ldr`), assembled and compared word by word: 153 of 204 words identical. Differences: four jump targets (word indexes 0x1c, 0x1e, 0x28, 0x2a, retargeted to the firmware's boot-info reader), the `PMCTL` block (the scratch register `USTAT1` becomes `USTAT3`, and one `PMCTL` constant `0x8010` becomes `0x8012`), and the user init tail (words 0xB2..0xCB replaced). Only counts and indexes are recorded here, no vendor words (D20, D128). The same 153 words match the `469_spi` and `479_spi` kernels too (they tie), so "ADI SPI loader kernel" is the exact claim ([cces-startup-boot-check](cces-startup-boot-check.md)). So the PLL sequence is ADI's stock one with the `PLLM`/`SDCKR` values changed by the vendor.
