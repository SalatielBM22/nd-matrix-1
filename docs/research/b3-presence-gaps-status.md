# B3 presence residual: status of the two gaps (Leslie ring DMA and processor `0x121E2B`)

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.68 update file (`https://www.nordkeyboards.com/wt/documents/1120/Update%20Nord%20Stage%204%20OS%20v1.68.zip`, downloaded in the cloud session to git-ignored `.reference/`, extracted into its own directory, never run, read only through `NS4_WAVE_TABLES`). Repo notes: [b3-processor-fw](b3-processor-fw.md) (D286), [b3-stage-fw](b3-stage-fw.md) (D288), [b3-leslie-fir-accel](b3-leslie-fir-accel.md) (D304), [b3-leslie-fir-tail](b3-leslie-fir-tail.md) (D306), [b3-leslie-pno-lane](b3-leslie-pno-lane.md) (D126), [leslie-locate](leslie-locate.md), [leslie-paths](leslie-paths.md), [organ-preamp-search](organ-preamp-search.md), [lle-amp-stage](lle-amp-stage.md), [oq36 transfer, D353], and the open PR 995 note `lle-leslie-amp-compare.md` (read with `git show origin/agy/lle-leslie-amp:docs/research/lle-leslie-amp-compare.md`, not edited).
- **Question:** [audio-remaining](audio-remaining.md) row 9 and the ROADMAP line of 2026-11-15 name two gaps behind the B3 presence residual (mid +3, brilliance +5 dB): the Leslie ring DMA and the B3 processor `0x121E2B`. After D286, D288, D304, D306 and D353, is either still a gap, what feeds the ring, what did the D126 placeholder get wrong, and what can be re-measured without local hardware data?

Tags follow `.agents/rules/provenance-in-code.md`. No firmware bytes, tables or disassembly are committed (D20, D128).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The processor `0x121E2B` is no longer a gap.** The 1,118 decoded rows run bit exact against the oracle golden (48 calls, every output word equal; the "more than 40 of 48 calls above 1e-6" assertion and the 1,118 rows are in [b3-processor-fw](b3-processor-fw.md) s1). Re-run in this session on the **v1.68** update file: `NS4_WAVE_TABLES=<v1.68 exe> cargo +1.100.0 test -p nord-core --lib b3_bass_fw` gave `76 passed; 0 failed; 0 ignored` (76 unit tests matched by the `b3_bass_fw` filter; the update file is 12,770,944 bytes, fnv1a64 `df4e8cc7e17c5375`, sha256 `75f3b686ed5fedaa28111d63e8c76004b5dfe1e3497d0634d5ff3441a92cdc4f`, whole `.exe` as downloaded; `NS4_WAVE_TABLES` takes the file, the container is located inside it), including `b3_processor_is_bit_exact_against_the_oracle_golden` and `decoded_chain_is_bit_exact_against_the_oracle_golden`. The golden CSVs are our own v1.66 captures, so this shows the v1.68 image rows give the same result as the v1.66 oracle on that input; it does not widen the input set | VERIFIED (test run, v1.68 file) |
| 2 | **The input set stays one chord (60 64 67, drawbars `888000000`, 48 oracle calls).** A denser set (more keys, drawbar and percussion states) needs the ARM capture of [b3-processor-fw](b3-processor-fw.md) s3 (`tools/organ_fb_pass.py`, about 90 s of Unicorn ARM emulation on the unpacked v1.66 image). It was not run in the cloud session (no unpacked ARM image, no `sharc-chain` oracle build), so no new bit-exactness claim beyond item 1 | NOT RUN (commands in s4) |
| 3 | **The ring DMA is closed by the FIR0 model, not by `RingDma`.** `DM(0x310C3000)` is the SHARC+ `FIR0_CTL1` (D304). `core::periph::fir_accel` (`sharc-sys --fir-accel`, `NS4_LLE_FIR_ACCEL=1`) runs the four chained 13-word TCBs (`TAPLEN=370`, `WINDOW=16`, `INIDX` / `OUTIDX` save-back). Its tests pass (`ctl1_rising_dmaen_executes_chained_tcbs_and_saves_back_indices`, `disabled_or_malformed_tcb_moves_nothing`, `fir_accel_is_off_by_default_and_executes_when_enabled`). `RingDma` (D126) read TCB words `[2..5]` as a copy of coefficients into the output buffer; that reading is wrong (it only matched the TCB shape) and its lane effect was exactly zero | VERIFIED (D304 run, tests in `nord-sharc`) |
| 4 | **`0x1256AD` / `0x1237F8` now run in the LLE passes** once the stage pump installs the chain: `NS4_LLE_FX_INSTALL=1000,25` (fabricated free slots) or `NS4_LLE_BOOT_POOLS=1` (D312, real slot counts, the ARM installs the chain itself). The 0 of 76 of the D126 note was the missing install, as that note said. What feeds the ring: the cabinet input `x' = 2^-7 x` that `0x1237F8` writes into the history ring (`c[-10] + 770`), where `x` is the dry lane copied into `0xC2E06` ([b3-leslie-feed](b3-leslie-feed.md)) through the per-record send gains of the program recall routing batch (pass 211, `0xC0230CC8`); with rotary off the chain is not installed and the run is byte identical to the dry one | VERIFIED (D304, D172, `b3-leslie-send-gains`) |
| 5 | **Native side.** Opt-in `--leslie firmware` with the 370-tap tail (`NS4_LESLIE_TAIL`, D306) takes the level gap to the LLE lane from -13.23 to -9.10 dB and 2 to 8 kHz from +8.44 to +5.18 dB; the opt-in B3 stage (`--b3-processor on`, D288) ties the processor to the clip within 0.1 dB per line. Both stay off by default (D22, D136); this note changes no default | VERIFIED (D306, D288) |
| 6 | **The clip residual (mid +3, brilliance +5 dB) cannot be re-measured here.** It needs the Part A demo video segment `organ_b3` and the Transkun note stream, neither available in the cloud session. The numbers on record: D304 LLE `pno1` brilliance +0.7 dB and width 0.277 against 0.271; the merged-stream baseline of [b3-leslie-fir-accel](b3-leslie-fir-accel.md) s3 (before D225): native `default` brilliance +1.3 dB, `leslie-fw` +5.7 dB; after D225, D351 measures the default at -9.5 dB re RMS on Chords n Solo (legacy +1.3), so the two sets are not comparable and the split between Chords n Solo and Old Forest stays the owner's call. What closes: the processor and the ring path (the two named gaps) are modelled. What does not: the native presence is still decided by the Leslie source level and the key click, which D351 left to the owner | PENDING local run (s4) |

## 2. What the D126 placeholder got wrong

| D126 reading | D304 reading |
|---|---|
| `7` then `0x107` copies `0x40` words from `0x96634` / `0x967FE` to `0xE31A6` / `0xE359E` | `0x7` = `EN \| CH=3`, `0x107` adds `DMAEN`; the accelerator filters `ILFIR = 0x32A` input words with the 370 coefficients at `0x96634..` / `0x967FE..` into `OLFIR = 0x40` words at `0xE31A6` / `0xE359E` and saves `INIDX` / `OUTIDX` back |
| Output equals a table copy | Output is a convolution; exact 402-tap IR with the 32 SW taps of `0x1237F8` (0 gap, 0 overlap) |
| Lane unchanged because `0x1256AD` never runs | Lane unchanged only while the chain is not installed; with the install the sawtooth (+25 dB at 2 to 8 kHz) disappears |

The `ringdma.rs` doc comment now says it is superseded.

## 3. Implications

1. Row 9 and the ROADMAP line of 2026-11-15 are closed as "two gaps": both pieces exist and are verified; what remains is the hardware comparison and the native presence level (D351, owner).
2. A native Leslie fed like the LLE (send gains from the recall batch, 402-tap cabinet) is the open piece for default-off audio; flipping it needs the D22 / D136 guard and owner approval.
3. `RingDma` can be deleted once nothing cites it; kept for now because `sharc-sys --ring-dma` is in the D126 reproduction commands.

## 4. Follow-ups (exact commands for a local session)

```bash
# a. bit exactness on a denser input set (needs target/fw_unpacked from v1.66, sharc-chain build)
cargo build --release -p nord-sharc --bin sharc-chain
uv run --with unicorn --with numpy python tools/organ_fb_pass.py script target/fw_unpacked/bank0_CODE.bin \
    target/fw_unpacked/bank0_SRAM.bin cap1.script --model 0 --keys 36,48,60,64,67,72,84 --cache target/settled.snap
python tools/organ_replay.py replay target/PNO/core1_sram.bin b3_m0.script \
    --gen 0x121bbe:0x121e28:I0=0xc00f2,I1=0xb52c7 --proc 0x121e2b:0x122293:I0=0xc00ea,I1=0xb472c --calls 400 --exe target/release/sharc-chain
# b. clip residuals with both pieces on (needs the Part A video segment and the Transkun stream)
NS4_LESLIE_TAIL=<tail.bin> uv run python tools/emu_vs_hw.py --only organ_b3 --events-from transkun --merge-gap 0.3
uv run python tools/dsp_lane_vs_hw.py --segment organ_b3 --slice-s 1.8   # LLE lane, NS4_LLE_FX_INSTALL=1000,25 NS4_LLE_FIR_ACCEL=1
```

Open: multi-note replay and the clip numbers of a/b (pending), the native send-gain model, and the surrogate sub ring (+14 dB) which is a lane-mix question, not the processor.
