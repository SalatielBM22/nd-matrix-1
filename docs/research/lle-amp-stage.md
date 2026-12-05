# LLE amp stage: input, contexts and the ORG comm (round 47)

Checked: 2026-12-05.

Sources: `lle_golden --dir C:/tmp/lledir5` (B3 Old Forest) and `--dir C:/tmp/voxrun` (Vox), scenarios `pno-key` and `fx-chain`, with `NS4_LLE_FX_INSTALL=1000,25`, `NS4_LLE_CORE_ALIAS=pno1:pno2`, `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2` and the new `NS4_LLE_PC_TRACE`; [lle-strip-scan](lle-strip-scan.md); [lle-fx-stage-install](lle-fx-stage-install.md) rounds 20 to 23. Traces are local scratch (D20, D128).

Question: where does the amp stage routine `0x124AF2` of FX core 1 read its input, does that buffer hold audio with the route on, and does the ORG comm produce the strip words `+0x82` / `+0x8C`?

## Method

New opt-in aid `NS4_LLE_PC_TRACE=name:LOPC:HIPC:LIMIT[:DMBASE:DMCOUNT]` with `NS4_LLE_PC_TRACE_FILE=PATH` (`golden/pc_trace.rs`, default off, interpreter tier only): the core's own step trace logs the register files and `DMCOUNT` data words at every instruction whose pc is in the range.

## Results

| # | Finding | Status |
|---|---|---|
| 1 | B3: `0x124AF2` is entered three times per pass. At entry `I0 = 0xB62BE` (the stage input), `I1` = a context at `0xB243A`, `0xB2574`, `0xB26AE` (stride `0x13A` words), `I9` = coefficient pointer `0x9437A` area. `I0` advances to `0xB62C0` after the first instructions. | EMPIRICAL |
| 2 | The input is **not** a strip word: `DM 0xB62BE..` is an internal buffer. With the route on it holds audio in one of the three entries of each pass (frames in pairs, first words `0x391C9D05 x2, 0x3924E86B x2, ...`, peak 0.142 over 6,000 ticks); the other two entries see zeros. Sampled after a tick the buffer is all zero (it is consumed within the pass). | EMPIRICAL |
| 3 | Vox does not run `0x124AF2` at all: no trace line in `0x124AF2..0x124B00` over 4,000 ticks; the first stage pc seen in `0x124000..0x125000` is `0x124CD0` (the second routine of round 23). | EMPIRICAL |
| 4 | ORG comm: `--scenario org-key` builds only `org2`, `fx1`, `fx2` (no `org1`); `--scenario fx-chain` builds `org1` and `org2`, and `DM 0xB0000 / 0xC0000` (80 words) of both stay zero for 5,000 ticks (peak 0). No key reaches the ORG comm in these scenarios (round 27), so no `+0x82` / `+0x8C` producer can show up here. | EMPIRICAL |

## Implications

- The amp stage is fed (audio at `0xB62BE`), so the inert amp types of round 22 are not a missing input on B3. The output side is next: the routine writes through `I2` / `I4` at `context + 0x41 / +0x49` (stage state) and the sum into the host must be found; whether the amp-type posts change the coefficient words read through `I9` (`PM 0x9437A..`) is not checked.
- Vox runs a different stage routine than B3, so Vox and B3 need separate stage studies.
- ORG needs the ARM to key comm 2 for a program that binds the organ there; no program in the local directories does it.

## Follow-ups

- Trace the output of `0x124AF2` (`I2` / `I4` targets) and the buffer that the mixer reads; compare with and without an amp-type change.
- Run the same trace for `0x124CD0` on Vox.
- Find a program (bank directory) whose organ layer is bound to the ORG comm and rescan `+0x82` / `+0x8C`.

## Addendum: the output side of `0x124AF2` (B3)

Traces at the entry (`0x124AF2`) and at the `RTS` (`0x124CCF`, listing `0x24999E`) with `DM 0xB62BE` (8 words), 6,000 ticks, 1,000 entries with audio.

| # | Finding | Status |
|---|---|---|
| 5 | The routine writes its result **in place**: the last instructions (`0x249974..0x24999A`, listing) mix the section outputs and store `DM(0..6, I0) = R0..R3`, so `DM 0xB62BE..` holds the stage output when it returns; `I2` / `I4` (`context + 0x41 / +0x49`) are the biquad state of the sections. | VERIFIED (listing and trace) |
| 6 | Settled, the stage is transparent: the output to input ratio of the 995 entries with audio above 1e-3 has median 0.976 (-0.2 dB, range 0.0086 to 0.989). The low ratios are the first entries after the note starts (0.03, a ramp up of the state or of the wet coefficient). | EMPIRICAL |
| 7 | Only the first of the three entries per pass sees audio (`I1 = 0xB243A`); the entries with `I1 = 0xB2574` and `0xB26AE` read zeros, so their input slots are empty: the chain that fills the other two input buffers does not run or has nothing to carry. | EMPIRICAL |

Reading: the amp stage does act on the lane (unity gain after the ramp) and leaves the result in `0xB62BE..`; that the host hash does not move with the amp type means either the types leave the unity response unchanged on this input, or what the mixer reads is not this buffer. The next trace is the readers of `0xB62BE` after the stage (a data read watch is not yet exposed to `lle_golden`).

## Addendum 2: who reads `DM 0xB62BE` (new `NS4_LLE_DM_RWATCH`)

New opt-in aid `NS4_LLE_DM_RWATCH=name:ADDR:LEN:LIMIT` with `NS4_LLE_DM_RWATCH_FILE=PATH` (`golden/rwatch.rs`, default off, interpreter tier): the core's load watch; the file lists, per pc, how many loads hit the window and the first address. B3, route on, `NS4_LLE_FX_INSTALL=1000,25`, `fx1:b62be:16`, 5,000 ticks:

| # | Finding | Status |
|---|---|---|
| 8 | 124 distinct pcs read `0xB62BE..`: the amp stage (`0x124AFB..0x124B28`, 10,854 loads each, and its tail `0x124CAF..0x124CB7`), the second stage routine (`0x124CD3..0x124CDD`, 7,236) and **about 110 pcs in `0x12189E..0x1225E3`** (4,522 loads each, the 35 chain elements of [fx-dsp-map](fx-dsp-map.md) s2, which all read the same four-frame buffer). `0xB62BE` is the shared working buffer of the whole chain, not the amp's private input. | EMPIRICAL |
| 9 | The last reader is the mixer at `0x1225DC` (listing `0x244BB8..0x244BDC`): `R0 = DM(0, I2)` with `I2 = DM(0xB62B2) = 0xB62BE` times `R15 = DM(0xB62B6)`, plus `DM(0xB62BA)` times the buffer `DM(0xB62B4) = 0xB62AA` (the send source), stored to `DM(0, I0)`. So the chain buffer is read by the mix after the chain, as a send/return: `0xB62AA` (source) times `F10` goes into `0xB62BE`, the chain runs on it, the result returns scaled by `R15` (stored at `0x244B9A`). | VERIFIED (listing and trace) |
| 10 | `R15 = DM(0xB62B6)` is **0.0 in all 2,261 traced mixer entries** (trace at `0x1225E1`, 5,000 ticks, `R11 = 1.0`), also in the entries after the note starts and when the chain buffer holds audio. So the term `DM(0, I2) * R15` of the mixer (the chain return) contributes nothing: this is a candidate for the zero weight of round 23. `R15` is stored at `0x244B9A` from `R10`, which the listing fills as `F10 = F11 + F7` at `0x244B66`. Caveat: the trace shows the PEx register file only (the stage is SIMD), and why the chain buffer holds audio while `R10` is 0 is not explained, so the cause of the zero (and what `F7` / `F11` are) is open. | EMPIRICAL (PEx view) |

Reading: the chain buffer is read by a mixer whose chain-return weight `R15` is 0 in every traced entry, so the stage output does not return to the bus whatever the amp type does; that matches the unchanged host hash of rounds 22 and 23. The three entries per pass are three send slots; which of them is open and why `R15` stays 0 are the next questions (read `F7`, `F11` and the SIMD PEy file at `0x244B66`, and the readers of `DM 0xB62B6` writers).

## Addendum 3: the send gain is a ramp slot; opening it does not move the host

Traces at `0x1225B3` (listing `0x244B66`) and `0x122566` (`0x244ACC`), the two unrolled copies of the send loop; `NS4_LLE_DM_POKE` at tick 1,500; B3, route on, `NS4_LLE_FX_INSTALL=1000,25`.

| # | Finding | Status |
|---|---|---|
| 11 | The send gain is a ramp state in a slot context (`I1`): `DM(-27, I1)` current `x`, `DM(-28, I1)` step per pass, `DM(-25, I1)` limit, `DM(-31, I1)` source buffer, `DM(-32, I1)` chain element, `DM(-30, I1)` next slot. Each pass: `x = CLIP(x + step, +-limit)`, send gain `F10 = x + limit`, return weight `R15 = F10`. The slot with source `0xB62AA` (context `0xB62EE`, words `0xB62D0..`) holds `step = -0.01`, `x = -0.5`, `limit = 0.5`: **closed at the clamp** (gain 0). The slot with source `0xC0478` (context `0xB6438`) is open (`x = +0.5`, gain 1.0). | VERIFIED (listing) / EMPIRICAL (values) |
| 12 | No ARM post touches `0xB62C0..0xB62FF` in a 12,000-tick run (posts to `0xB6506` and `0xB6518` exist, the other stage words are the five gain words of rounds 20 and 23). The slot was initialised by the DSP and the ARM never reopens it in this program. | EMPIRICAL |
| 13 | Poking `DM 0xB62D2 = +0.01` (`NS4_LLE_DM_POKE=fx1:b62d2:3c23d70a:1500`) opens the slot (`x` reaches 0.5, `R10 = 0.51`, `R15 = 1.0` from the 1,130th mixer entry on), and **the host hash is unchanged** (`1bb50d7b350d2242`, -23.8 / -32.9 dBFS, same bands as without). So with the chain return fully open the host still does not change: the mixer destination `0xB62AA` (also the send source, read by the chain elements at `0x12186B..`) does not reach the host, or what the chain does to it cancels. | EMPIRICAL |

Reading: the zero return weight of addendum 2 is real but not the cause of the gap: opening it changes nothing at the host. The bus that the gate stage reads (`0xC0470` / `0xC0478`, read at `0x121746`, `0x121779`, `0x122651`) is the next place: find the writers of `0xC0470..0xC047F` and compare with `0xB62AA`.

## Addendum 4: term-by-term accounting of the FX core 1 output (B3 and Vox)

Listing `0x244FC0..0x2450FE` (pc `0x1227E0..`): the host output block `DM 0xC04D8..0xC04DF` is `-(DM 0xC2882 + DM 0xC2872 + DM 0xC04C0)` per word pair (and `DM 0xC04E0` is `+(0xC288A + 0xC287A + 0xC04C8)`), then each word times the smoothed master gain and `CLIP`ped (`0x2450CE..0x245110`). Terms, with the producers (VERIFIED, listing): `0xC2872` is the accumulator `0xC2862` (gated buses plus the ungated `+0x68 / +0x6C` inputs, round 41) through a four-section biquad cascade (`PM 0x945F2`, state `0xC28B0`); `0xC287A` the same for `0xC286A`; `0xC2882` / `0xC288A` the output of a second unit stage (unit list `PM 0x94606`, listing `0x244EBA..0x244FBA`); `0xC04C0` / `0xC04C8` copies of strip words `+0xB4..` (the 20-word copy at `0x244BF8`). The master gain is `state * DM(0xB6519) * DM(0xB651A)`, with `DM(0xB6518) = 1.0` (volume event), `DM(0xB6519) = 1.0` and `DM(0xB651A) = 0.1866` (DSP image constant, not an ARM post; `state` ramps to 1.0 within about 3,000 ticks).

Levels (dBFS, taken from the 8-word blocks after each tick from tick 3,000, `NS4_LLE_FX_INSTALL=1000,25`, route on, 8,000 ticks; the words that carry the signal are the L words, the other block words are 0):

| Term | B3 rms / peak | Vox rms / peak |
|---|---|---|
| accumulator `0xC2862` | -27.1 / -14.8 | -35.6 / -18.8 |
| filtered `0xC2872` | -24.1 / -14.7 | -32.6 / -18.6 |
| unit stage `0xC2882` | -25.8 / -16.2 | 0 (silent) |
| strip copy `0xC04C0` | 0 | 0 |
| output `0xC04D8` | -33.5 / -24.1 | -47.2 / -33.2 |
| output + 14.6 dB (master constant removed) | -18.9 / -9.5 | -32.6 / -18.6 |
| native render (rms / peak) | -19.5 / -7.5 | -20.2 / -6.1 |

EMPIRICAL (one boot per program; native values are the two-channel `core_vs_lle` renders, so the comparison is within a few dB).

Reading:
- **B3:** the LLE sum before the master constant is within about 1 dB RMS of the native render (-18.9 against -19.5). The 13 to 16 dB host gap is therefore the master constant `0.1866` (-14.6 dB): the chain's output multiply, measured in the oracle path (`fx-oracle-live.md`, `brightness-downstream-oracle.md`) and open as OQ20 (how the engine's per-layer scales map onto it). It is not a missing signal term on B3.
- **Vox:** the filtered accumulator is 12 dB below native even without the master constant (-32.6 against -20.2) and the second unit stage `0xC2882` is silent, while B3 has it at -25.8: a term is missing on Vox (the unit list of Vox does not run `0x124AF2`, addendum 1, finding 3).
- The unit stage `0xC2882` carries as much level as the accumulator on B3: it is the program's FX return and is the term to name on Vox.

Follow-ups: what feeds `0xC2882` on B3 (readers of its sources, unit list `PM 0x94606`) and why Vox's list leaves it silent; OQ20 for the master constant.

## Round 47 addendum 5: the second unit stage is gated per unit; Vox's gates are closed

Checked 2026-12-05. Sources: `NS4_LLE_PC_TRACE=fx1:122785:122785:9000:c28d0:64` (listing `0x244F0A`, the `MAX(F10,F14)` gate, with the unit contexts dumped), `NS4_LLE_DM_POKE`, 5,000 and 12,000 ticks, route + `NS4_LLE_FX_INSTALL=1000,25`. Question: what feeds `0xC2882` on B3 and why is it silent on Vox.

Findings:
14. The unit list `PM 0x94606` holds three contexts (`I3 = 0xC28F0`, `0xC28FF`, `0xC290E`, 15 words apart; the loop runs `LCNTR = 3`). Sources `DM(-32,I3)` = `0xC0458`, `0xC0460`, `0xC0468` on both programs.
15. Each unit has a gate: `gate = state*coef + target*(1-coef)` (`DM(-29)` state, `DM(-27)` coef 0.995 = `0x3F7EB851`, `DM(-31)` target), then `MAX(gate, 0)`. B3: target `1.0` for all three, gate 1.0 (open). Vox: target `0xBD4CCCCD` = -0.05 (`DM(-31)` and `DM(-30)`), state 0, gate 0 (closed). So `0xC2882` is silent on Vox because the units are gated off, not because their sources are empty.
16. Experiment (not a model): poking the six target words `0xC28D1/D2`, `0xC28E0/E1`, `0xC28EF/F0` to 1.0 at tick 1500 on Vox lifts the host peak from -33.0 to -28.0 dBFS (hash `c30a167aeb84a67a`, +5 dB); B3 is unchanged (`1bb50d7b350d2242`). Native Vox peak is -6.1 dBFS, so 22 dB remain.

Follow-ups: what writes the unit targets on hardware (an ARM post or a ramp slot like the send gain; nothing in the strip scan touches `0xC28D0..`), what fills `0xC0458..0xC0468`, then candidates (a) lane scale and (b) host edge.
