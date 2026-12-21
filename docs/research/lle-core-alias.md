# LLE core alias: the other core's data window (round 44)

Checked: 2026-12-05.

Sources: `lle_golden --dir C:/tmp/lledir5` (B3 Old Forest) and `--dir C:/tmp/voxrun` (Vox), scenario `pno-key`, 5,000 and 8,000 ticks, release build; PNO and ORG L2 transmit descriptors of rounds 25, 42; listing of FX core 1 (round 41, `0x24286E..0x2428CE`); [lle-fx-stage-install](lle-fx-stage-install.md) rounds 42, 43 (in PR 841). All dumps and level numbers are local scratch (D20, D128).

Question: what lands in the strip word `+0x68` of FX core 1 when PNO core 1 can write into PNO core 2's data memory, and does PNO core 2's code take part?

## Method

`NS4_LLE_CORE_ALIAS=pno1:pno2` (D287): writes of `pno1` into word addresses `0x0A200000..0x0A2FFFFF` are written to `DM(addr - 0x0A200000)` of `pno2` after every ARM tick. Default off; with it off the B3 digest is unchanged (host hash `72538552d522a859` at 5,000 ticks, as before).

## Findings

| # | Finding | Status |
|---|---|---|
| 1 | With the link, core 2 `DM 0xB0000` and `0xC0000` get non-zero words from tick 1 to 2 (4,373 and 4,375 of 5,000 ticks non-zero). The writer is PNO core 1, not core 2: the words arrive through the window and `pno2` stays silent (peak 0, same hash as without the link). | EMPIRICAL |
| 2 | The audio is in words **24 to 27** of both 80-word blocks: two frames of four words (24=25, 26=27), peak 0.0986 on B3 (-20.1 dBFS, equal to the lane peak of round 42, -20.0). Words 36, 37, 76, 77 hold constants, words 200 to 219 (the `+0xC8` records) hold `0xC2C44000 / 0x5A78F000` pairs and other state. | EMPIRICAL |
| 3 | Block word 24 of the **third** receive block (`0xC020C`, strip `+0x50`) is strip `+0x68`, the first of the three ungated input reads (round 41). So the PNO core 1 words 24 to 27 land exactly on the ungated dry input, which is evidence (not a capture) that the third block is the PNO transmit. | EMPIRICAL |
| 4 | Copying the core 2 block (`NS4_LLE_DM_COPY=pno2:c0000:fx1:c020c:80`) into FX core 1: B3 host peak -29.5 dBFS (native `pno-key_core_all` -7.5), Vox host peak -38.8 dBFS (native -6.1). Copies into the first or second block (`0xC01BC`, `0xC01E4`) change nothing (Vox stays silent). `b0000` gives the same peak as `c0000`, other hash. | EMPIRICAL |
| 5 | PNO core 2's code is not on this path: the transmit source words are written by core 1. The `+0xC8` records are not the audio path either (the audio words are at 24 to 27); their 20-word format stays undecoded, no run reads them. | EMPIRICAL |

## Implications

- The organ voice of PNO core 1 reaches the strip without any core 2 pass code; the LLE only lacked the window.
- The ungated dry path is real for the word values; the level gap to native (-22 dB B3, -33 dB Vox) is not explained by the route, the chain stages (amp, spring) stay inert stubs.
- Reads of the window are not mirrored and the timing is per tick, so the model is a faithful route only for this one-way flow.

## Follow-ups

- Transmit DMA model (2D descriptors, X2 Y40) into the strip, replacing `NS4_LLE_DM_COPY` as a test aid.
- Per-pass forwarding; mirror reads.
- Which transmit source feeds blocks 1 and 2 (ORG core 1 own and window buffers).
- Decode the 20-word `+0xC8` records if a consumer is found.

## Update 2026-12-21: window reads and per-pass delivery (D373)

Checked: 2026-12-21. Sources: `crates/nord-lle/src/core_alias.rs`, `nord-sharc/src/core/window.rs`, `runner/audio_bus.rs` (`PassHook`), the transfer path of [oq36-pno-fx-transfer](oq36-pno-fx-transfer.md) (D353: PNO core 1 writes the Master Clock word through the MP aliases `DM(0xB015C)` / `DM(0xB015E)` and the 2D SPORT descriptors read it). Question: can the other core's memory also be read through the alias, and can a write be seen in the same tick?

Opt-in `NS4_LLE_CORE_ALIAS_OPTS=reads,pass` (default off: without the option no pass hook and no read log are installed; the pinned golden digest test skips on this machine for lack of `NS4_LLE_DIR`, so no digest run is recorded here):

| Option | Behaviour | Status |
|---|---|---|
| `reads` | window addresses a chip reads are logged; their values are refreshed from the other chip's `DM(addr - base)` before the reader's pass and after the other chip's pass; the first read of a new address returns the old value | ASSUMED (the hardware reads the live word; the model has a one-read lag per new address) |
| `pass` | window writes reach the other chip right after the writer's pass, so a chip that runs later in the same tick sees them | ASSUMED (hardware writes are immediate; pass granularity is the finest the model has) |

Checks: unit tests in `core_alias.rs` and `core/window.rs` (failing without the option). Not done: a run of the D353 transfer on a real bank with the options (needs the local `.reference` bank), and the 2D SPORT receive descriptors that read the alias on hardware.

Follow-ups: replace the one-read lag by a read-through once the engine owns both cores' memories; measure the pass skew on a real B3 run.
