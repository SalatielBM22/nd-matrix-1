# Who writes the SY pitch entry `e`: the run with the SY interrupt unblocked (no writer)

- **Checked:** 2026-12-22.
- **Sources (local, never committed, D20 / D128):** OS v1.66 images (`target/fw_unpacked/`, `ns4_dsp_images.py`), the v1.66 factory bank served as flash (`NS4_LLE_FLASH_IMAGE`), an EEPROM holding "Acoustic Guitar". Code: `crates/nord-sharc/src/runner/sy_service_feed.rs`, `lle_engine_run --sy-service-feed`. Background: [lle-flash-reads](lle-flash-reads.md) section 3d and follow-up 1, [sy-pitch-entry-writer](sy-pitch-entry-writer.md), [sy-flash-bus-hunt](sy-flash-bus-hunt.md), [sy-flash-service-hunt](sy-flash-service-hunt.md), [golden-audio](golden-audio.md) s21.
- **Question (OQ22):** once the SY audio interrupt can leave the flash service loop, does anything write the entry at `DM(0x9354A + index)`?

## 1. The blocker and the opt-in feed

The SY faulted at tick 0: `interrupt 17 not finished in 2000000 steps (pc 0x1c0874)`. The ARM claims the bus with `DM(0x93DF6) = 1`, and the interrupt then turns in the service loop `0x1C0869..0x1C0875`. Each turn drains the command ring, and the loop ends only when the release `DM(0x93DF6) = 0` has been drained. The engine filled the ring before the interrupt only.

| Model item (`--sy-service-feed`, default off) | Value | Tag |
|---|---|---|
| When | each time the pc is at `0x1C0869` | VERIFIED (listing: top of the loop) |
| What | the next queued pair, written at the DMA write index `DM(0x2400)` | ASSUMED stand-in for the port DMA |
| Pairs per turn | 1 (the D275 pace) | ASSUMED |
| Ring length | `0x280` words (`0x93046` to the flag word `0x932C6`) | ASSUMED; consistent with a run that reads the ring for 24,000 ticks, not proven |
| Checksum job | a pending `DM(0xB6510)` is cleared at `0x1C08C8` and counted | ASSUMED stand-in, section 2 |

## 2. The checksum job is skipped

With the feed alone the run reached pass 1,634 and stopped in the checksum service (`0x1C09D0`, `DO ... LCNTR = R0` with `R0 = 0`). The ARM sends the job list as pairs at DM words `0..0x5B` (writers around `0xC0248680` and `0xC02487A4`, index from an object field), then `DM(0xB6510) = 0x2E`. The SY reads its list at `DM(0xB6511)`, which the image sets to `0x941F7`, where it finds zeros. How the hardware joins the two is **not known**; no rebase was guessed. The job's destination is the staging buffer, not the pitch window ([sy-flash-service-hunt](sy-flash-service-hunt.md)), so skipping it does not remove a candidate writer of `e` found so far.

## 3. Result

Run record: `main` at `9dae588b` plus this change, one note (tick 1500, note 60, velocity 100), 24,000 ticks (1 s), two runs with identical digests.

| Question | Measured | Tag |
|---|---|---|
| Does the SY leave the loop? | yes; 24,000 ticks, no fault, 28,662 SY messages routed, 1 checksum job skipped | VERIFIED (run) |
| Does the note reach the voice? | 23 messages more than without the note, among them voice 0 states `0x1C0794`, `0x1C07CD`, `0x1C084C` and `DM(0x9219E) = 0x04000000` | VERIFIED (message diff) |
| Which entry does the voice read? | `DM(0x9219E)`: the voice reset writes `0x04000036` (slot `0x36`), the ARM then writes `0x04000000`: **slot 0, `DM(0x9354A)`** | VERIFIED (store watch), reading of the pair word as in [sy-pitch-entry-writer](sy-pitch-entry-writer.md) |
| ARM messages into `0x93500..0x935F0` | **0** of 28,662; all use opcode 0 | VERIFIED (message dump) |
| SY stores into `0x9354A..0x9357F` (54 entry words) | **0**, all words stay zero | VERIFIED (store watch) |
| SY stores elsewhere in `0x9354A..0x935EA` | 7, at `0x935D4..0x935D7` and `0x935E2`, pc `0x1C0C8D`: external-port chain source words, not entries ([golden-audio](golden-audio.md) s21) | VERIFIED (store watch) |
| Same with the SY external-port DMA model switched on | same 7 stores (one temporary, uncommitted run; the external memory of the SY node is empty in it) | VERIFIED (run) |
| Step word `DM(0x9242D)` | 43,400 stores, all from pc `0x1C06F7`, first value 0, final value 0 | VERIFIED (store watch) |
| Output | silent without the note; with it a **constant** `-0.03553` from tick 1729 on: a voice held on one sample by step 0, not a tone | VERIFIED (`--wav`) |

The digest without the flag is the same as `main`'s (4,000 ticks, `67af425c08e03878`).

## Reproduce

Build `target/lledir`: `arm/bank0_{CODE,SRAM}.bin` from `ns4 inspect --unpack`, `arm/eeprom.bin` as `eeprom-sample.bin` of [lle-flash-reads](lle-flash-reads.md) section 2, and `SY/core1_sram.bin` from

```bash
python3 tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/DSP
```

```bash
python3 tools/ns4_dsp_raw.py target/DSP/dsp_image_3_SY1SY2.bin --sram target/lledir/SY/core1_sram.bin
```

```bash
NS4_LLE_FLASH_IMAGE="$PWD/.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" cargo run --release -p nord-tools --bin lle_engine_run -- --dir target/lledir --boot-gpio-ready --keep-boot-ports --boot-budget 15000000000 --irq-tick-step 1 --sy-service-feed --ticks 24000 --note-on 1500:60:100 --trace-sy-store 0x9354a:160
```

## Implications

- The DSP side block of follow-up 1 is gone, and the answer does not change: no ARM message, no SY store and no modelled DMA writes `e` for the played note. `--sample-pitch fw` stays opt-in (D65).
- The feed is a diagnostic. Its audio is a constant level and must not be read as a Sample voice.

## Follow-ups

1. Whether the program's sample member is among the placed files (102 files of the bank are skipped) and whether the ARM sample bind ran for it. Not checked.
2. What the ARM reads back from the SY that the return model answers with 0, starting with the checksum list base of section 2. An ARM path that depends on such a word would be skipped silently.
3. Hardware: a capture that shows a non-zero `e`, or the step word, for a Sample note (no hardware here).
