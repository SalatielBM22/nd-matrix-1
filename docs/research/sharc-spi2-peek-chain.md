# SPI2 peek port, chained descriptors and P6b: not a stall on the measured ORG Core1 path, unreachable in nord-lle

Checked 2026-12-21. Sources: ORG image `target/DSP/dsp_image_2_ORG.bin` through `python tools/ns4_dsp_ldr.py ... --sram DIR` (`core1_sram.bin`, `core1_l2.bin`; local, D20/D128), `sharc-run` (release, `CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 build --release -p nord-sharc --bin sharc-run`), `crates/nord-sharc/src/core/periph/{dma,spi2,glue}.rs`, [sharc-chip-identity](sharc-chip-identity.md), [sharc-periph-probes-21573](sharc-periph-probes-21573.md), D364, D372.
Question: do the P6b peek-port timing, SPI2 completion or chained descriptor lists stall the ORG Core1 init, and can they stall an LLE boot? Scope: only the ORG Core1 init under `sharc-run --sc57x 1` was run; no other image or core.

## Findings

| # | Finding | Status |
|---|---|---|
| 1 | `nord-lle` never enables `Sc57x` (`grep -rn "sc57x\|spi2" crates/nord-lle` is empty). The LLE delivers ARM messages by writing strip words into DM; the SPI2 peek port, the SPI2 registers and the descriptor DMA exist only under `sharc-run --sc57x` and `sharc-org --sc57x`. So "no stall" in the LLE is true by absence, not by measurement. | VERIFIED (grep) |
| 2 | ORG Core1 init under `--sc57x 1` (command below): reaches the idle loop (pc `0x125df3..0x125df8`, `SPI2.CTL = 0x6511`, 78 device reads, 2 interrupts taken) with the scripted SEC/CGU values only. Before and after this PR the run is the same (no code change). The "before" run (no `--dev`, first command below) polls at `0x125c0e` forever (249,988 device reads over 3,000,000 steps), with them the loop is left at step 1,387 (`--watch 0xB00E1`: `write DM(0xb00e1) = 0x0 at pc 0x125e36, step 1387`). | EMPIRICAL (run) |
| 3 | SPI2 completion: `TFIFO` writes `0xCAFEBABE` twice, then every 3-word ARM frame yields one 3-word reply; the run with `--spi2-rx 0x20004188,0x20004190,0x20004188` ends with `tx words: cafebabe 20004188 20004188 cafebabe cafebabe` (init words first, 5 in total) and `rx queued 0`. Nothing waits on SPI2. | EMPIRICAL (run) |
| 4 | Chained descriptors: the RX ring in L2 (`0x20004160`, 3 descriptors) chains through `DSCPTR_NXT`; the model follows it (`dma 0x31046280 Spi2Rx ... cur desc 0x2000416c`, then `0x20004160`). **Only the first descriptor has `TRIG`:** CFG words are `0x424223`, `0x24223`, `0x24223`. [sharc-chip-identity](sharc-chip-identity.md) section 5 and the older `glue.rs` test wrote all three as `0x424223`. With the real words one reply follows each 3-word frame (the first word triggers, the next two do not), which fits the 3-word peek/poke frames of [dsp-rx-protocol](dsp-rx-protocol.md) (frame size ASSUMED from that note, not measured here). Test `a_three_word_frame_gets_one_three_word_reply`. | EMPIRICAL (local image words via `ns4_dsp_ldr.py`; the test uses typed-in synthetic copies) |
| 5 | P6b (descriptor fetched before or after the trigger) is not decided: the simulator ignores `TWAIT` in a fetched descriptor (D372). The model keeps "fetched at load time", ASSUMED; a silicon or ARM-side trace is needed. No firmware path waits on that timing in the oracle, so it changes no result. | ASSUMED |

## Reproduce

```bash
# before: no scripted device values, polls forever
sharc-run IMG/ORG/core1_sram.bin 0x125c88 3000000 --sc57x 1 --l2 0x20000000:IMG/ORG/core1_l2.bin --spi2-rx 0x20004188
# after: scripted values
python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out IMG
python tools/ns4_dsp_ldr.py IMG/dsp_image_2_ORG.bin --sram IMG/ORG
sharc-run IMG/ORG/core1_sram.bin 0x125c88 3000000 --sc57x 1 --l2 0x20000000:IMG/ORG/core1_l2.bin \
  --dev 0x3108d008=5 --dev 0x28ac0380=1 --dev 0x3108c06c=0x400 --dev 0x3108c00c=4 --flag 1=1 --sec-raise 90 \
  --spi2-rx 0x20004188,0x20004190,0x20004188
uv run python -I -c "import struct,sys;d=open(sys.argv[1],'rb').read();print([hex(struct.unpack_from('<I',d,a)[0]) for a in range(0x4160,0x41b0,4)])" IMG/ORG/core1_l2.bin
```

## Implications

- On the measured path the three gaps change nothing and nord-lle cannot reach them; modelling them further would add unverifiable behaviour (the simulator has no SPI model, P6b is inconclusive).
- Wiring `Sc57x` into LLE chips is the real prerequisite (D364 follow-up) and only pays off once a path needs the SPI2 link instead of direct DM writes.

## Follow-ups

1. Measure fetch timing and `TWAIT` on silicon or from an ARM-side trace (P6b).
2. Correct the CFG column in `sharc-chip-identity.md` section 5 (done in this PR; the `glue.rs` and `dma.rs` tests now use the image CFG words).
3. Enable `Sc57x` on LLE chips when a message path needs it.
