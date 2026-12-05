# B3 Leslie install: the firmware stage pump writes it; the Leslie input lane is the missing producer

**Checked:** 2026-12-05
**Sources (local, never committed):** the LLE engine (`lle_golden --dir C:/tmp/lledir5 --scenario pno-key`, B3 Old Forest boot log, scratch), the opt-in firmware stage pump host `NS4_LLE_FX_INSTALL=1000,25` ([lle-fx-stage-install](lle-fx-stage-install.md) rounds 11 to 23), `NS4_LLE_PC_TRACE`, `NS4_LLE_DM_DUMP`, `NS4_LLE_DM_COPY`, the ARM boot log `target/bulk/pno_core1.script`, `target/bulk/pno_l2.script`, `target/PNO/core1_l2.bin`. Numbers and addresses only.
**Question:** what writes the PNO core 1 chain heads `DM 0xC2F48 / 0xC2F82 / 0xC2FBC / 0xC2FD6` and `0xC2E00..0xC3100`, and why does the Leslie not change the B3 lane (OQ42, D190)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Answer in short

| # | Result | Tag |
|---|---|---|
| 1 | **The installer is the ARM's own FX stage pump**: the writers `0xC021D928 / 0xC021DA80 / 0xC021DC14` post the 18 rows of the PNO core 1 chain (slot kinds `0x46..=0x57`, row table `0xC0547668`, address `0x2830BD28 + ...` = `DM 0xC2F4A ...`, [lle-fx-stage-install](lle-fx-stage-install.md) round 18). They run only when the pool of the task has a free write slot, so no ARM word stream of a recall contains them (D138, D155, D190 rows 1 to 4 are consistent). On hardware what creates the free slots is not found; the opt-in host `FxInstallAt` fabricates them | VERIFIED (rounds 12 to 18, re-run here) |
| 2 | With the pump driven (`pno-key`, 6,000 ticks) the chain region holds the firmware's own rows. Heads: `DM 0xC2F48 = 0xC2FBC`, `0xC2F82 = 0xC2E4A` (null), `0xC2FBC = 0xC2F6A`, `0xC2FD6 = 0xC2E4A` (null). Element `E = 0xC2F6A`: routine `0x1256AD` (the Leslie), input pair `DM 0xC013A`, state `DM 0xB2F2A`, next `0xC2F72`, gain words `E-28..E-25 = 0.005, 0.5, 0.5, 0.5` (loop gain `clip(0.5 + 0.005, +-0.5) + 0.5` = 1.0, not muted). Element `E = 0xC2FBC`: routine `0x123536`, input `0xC010A`. Other rows hold `0x126367`, `0x124232`, `0x125037` and the null routine `0x12637B` | VERIFIED (`NS4_LLE_DM_DUMP=pno1:C2E00:576`) |
| 3 | **`0x1256AD` executes** on PNO core 1 in this run (`NS4_LLE_PC_TRACE=pno1:1256AD:1256AD`, 12 of 12 lines, `I0 = 0xC2E1A`, `I1 = 0xB2F2A`), the first time in the live engine path; in the ARM word-stream oracle runs it never ran (D138: 0 of 2,441) | VERIFIED (run) |
| 4 | **Its input is silent**: `DM 0xC013A..0xC013D` is 0 at the end of the run, while the lanes `0xC010A..D`, `0xC012A..D`, `0xC014A..D` carry about 6e-4 signal and the B3 slot output `0xC00EA..ED` about 1e-7 at the end. The lane `0xC013A` is the fifth 16 word lane after `0xC00EA`. The state block `0xB2F00..` is filled by the ARM (34 nonzero words of 64) | VERIFIED (`NS4_LLE_DM_DUMP`) |
| 5 | Copying the dry lane into the Leslie input (`NS4_LLE_DM_COPY=pno1:C00EA:pno1:C013A:4`, 12,000 ticks) leaves every hash unchanged (pno1 `454ded90a0698ab7`, host `380261693ccbffd9`, band energies equal): the Leslie output is not on the lane that the chip transmits, as [b3-leslie-chain-link](b3-leslie-chain-link.md) row 6 read (hand-over by the ring DMA through `DM(E-24)`, ASSUMED) | VERIFIED (run, 2 runs); the hand-over stays ASSUMED |
| 6 | **The L2 block is not code** (D291, [b3-stage-fw](b3-stage-fw.md) s5): 5,910 int16 pairs of a smooth waveform table, no entry address, no chain literal | VERIFIED |

## 2. Exact missing input

- **(a)** What fills the free write slots of the stage pools on hardware (the pump skips a task at `0xC021F408` without a free slot; `FxInstallAt` creates `0x9300_0000..` slots, [lle-fx-stage-install](lle-fx-stage-install.md) round 12). Without it nothing installs the chain on the ARM path.
- **(b)** The producer of `DM 0xC013A..0xC013D` (the Leslie input, lane 5 after `0xC00EA`); the B3 slot writes only `0xC00EA..`.
- **(c)** The consumer of the Leslie output (ring `DM(E-24)` hand-over by DMA, [organ-preamp-search](organ-preamp-search.md) s6.1): copying the input does not move the transmitted lane.

So a presence figure for the installed Leslie cannot be measured yet: the lane is byte identical with the chain installed and fed, and the 1.0 loop gain already passes silence.

## Implications

- OQ42 narrows from "what installs the element words" to the three items above; the install itself is the firmware's pump, whose trigger on hardware is unknown (a). No engine change, no default change.
- A next experiment: trace the writers of `0xC013A` and of the ring behind `DM(E-24)` (`NS4_LLE_PC_TRACE` on the other slot routines `0x121B33`, `0x122B85`).

## Follow-ups

1. Find the ARM event that makes the stage pools free a slot on hardware (item a).
2. Find the DSP routine that writes `DM 0xC013A` (item b) and the ring consumer (item c).
