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

## Round 47 addendum 6: who sets the unit gates, what fills the buses, and the host edge in DAC terms

Checked 2026-12-05. Sources: [lle-fx-stage-install](lle-fx-stage-install.md) rounds 35 to 38 (ARM probes), `NS4_LLE_DM_DUMP` and `NS4_LLE_DM_RWATCH` on `fx1:c0458:24` (route + `NS4_LLE_FX_INSTALL=1000,25`, 6,000 ticks), [piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md) s1 (DAC word), the 12,000-tick host levels of addendum 1 to 5. Question: writers of the unit targets `0xC28D0..`, what fills `0xC0458..`, and how the host tap maps to the DAC word.

Findings:
17. **Writers of the unit targets: an ARM post, not a ramp slot.** The ten words (`0xC2893/94`, `0xC28A2/A3`, `0xC28D1/D2`, `0xC28E0/E1`, `0xC28EF/F0`) are posted by the store wrapper `0xC022E2D0` from the layer-matrix vector, `1.0` when `Edt_Com_kEffectsRvbGlobal == 1` (B3) and `-0.05` otherwise (Vox); nothing else writes them (round 36 to 38, VERIFIED by store census). So Vox's closed gates are what the firmware sends on hardware too; the addendum 5 poke is a probe, not a missing write. The audio of a per-program-reverb program must therefore reach FX core 1 by the ungated strip words `+0x68..` or another route (round 41).
18. **What fills `0xC0458..`.** Only bus 0 carries signal: `0xC0458..0xC045F` holds the 4 stereo frames of the lane (B3 and Vox, both nonzero) and `0xC0460..0xC046F` are zero in both programs. 120 reads per 8,000 ticks at the gate stage (`0x122782`, `0x122785`, `0x1227B1`, `0x1227B3`) and 42 per chain element. The harness lane lands in bus 0 only; the other two buses and the `0xC0470/78` pair stay empty.
19. **Host edge in DAC terms.** The golden WAV holds the FX core 1 master words `x` (sign applied, float, full scale 1.0 = `x`). The DAC word is `fix(clip(2 x, 0.999))`, so in the native renders' unit (DAC fraction) the host reads **+6.02 dB** higher than the WAV (VERIFIED, piano-receiver-scale s1; `0.1866` already inside `x`). Applied to the 12,000-tick `pno-key` levels (route + install, EMPIRICAL):

| | host WAV peak / RMS | DAC terms | native | gap |
|---|---|---|---|---|
| B3 Old Forest | -23.8 / -32.9 | -17.8 / -26.9 | -7.5 / -19.5 | 10.3 / 7.4 dB |
| Vox | -33.0 / -47.8 | -27.0 / -41.8 | -6.1 / -20.2 | 20.9 / 21.6 dB |
| Vox, gates poked open | -28.0 / n.m. | -22.0 / n.m. | -6.1 / -20.2 | 15.9 dB (peak) |

So the host edge accounts for 6 dB of the earlier 14 to 16 dB B3 gap; 7 to 10 dB remain on B3 and about 21 dB on Vox. Lane to DAC in the LLE is +2.3 dB peak on B3 (lane -20.1 to DAC -17.8) and -2.8 dB on Vox (lane -24.2 to -27.0); the native lane to final is +13 dB RMS on Vox (lane -33.4 to -20.2, `vox-level-fw`). The lane scale itself matches the native one for Vox (native bank x swell reads -33.35 against the LLE lane -33.5 held RMS), so the missing level is downstream of the lane: a gain of about 21 dB RMS between the lane and the DAC on Vox that the LLE path does not apply. B3's lane RMS was not measured here.

Reading: candidate (b) is settled to 6 dB and the sign (`out_sign`), (a) is not the cause on Vox. What is left is a chain gain on hardware that the engine does not run: either the real second FX stage (FX core 2 is silent in the LLE, host = FX core 1 output, same hash) or inputs on the other strip words (the 12 Vox words `+0x68..+0x6B`, `+0x8C..+0x93` of the sensitivity scan: only `+0x68` is fed). EMPIRICAL, one boot per program.

Follow-ups: (1) feed `+0x8C..+0x93` (the other Vox-sensitive words) from the PNO core 1 organ words and re-measure; (2) measure B3's lane RMS to close its 7.4 dB; (3) check whether FX core 2 adds gain on hardware before the DAC (its output pointer `DM(0xC03D7)` reads 0 in the LLE).

## Round 47 addendum 7: the host is FX core 1; FX core 2 enters it at strip `+0x8C`

Checked 2026-12-05. Sources: FX loader L2 `C:/tmp/lledir5/FX/core1_l2.bin` (descriptor lists at `0x20004000..0x20004348`, parsed word by word), `NS4_LLE_DM_DUMP` of `fx1:c0450`, `fx2:c03d0`, FX1 listing `0x2425A6..0x242694` (buffer set select), [fx-dsp-map](fx-dsp-map.md) s2 (FX2 output pointer), `NS4_LLE_FX_DUP`, 12,000 ticks `pno-key`, route + `NS4_LLE_FX_INSTALL=1000,25`. Question: is the real host output FX2 or FX1+FX2, and what feeds the strip words `+0x8C..+0x93`.

Findings:
20. **FX1 owns the output buffer.** The FX1 pass stores the 8 DAC words (`fix(clip(2x))`, addendum 6) through `I0 = DM(0xC0454)`, which the buffer set select (`0x2425A6..0x2425F0`) sets to `0xC0430` (ping set, `DM(0xC0450) == 0x28300830`) or `0xC0440`. The loader list at `0x20004000` is exactly that pair: `{ADDRSTART 0x283010C0 (Core 1 DM 0xC0430), CFG 0x44225, XCNT 16, XMOD 4}` and `{0x28301100 (DM 0xC0440), same}`, ring of two. `CFG ...5` against `...3` of the receive lists (`0x44223`, the PNO 2D lists `0x04064223`) reads as transmit against receive (the WNR bit; ASSUMED from the pattern, not decoded against the DMA register file). No list in the FX image transmits from Core 2's output pointer, so FX1's pair is the only DAC-like buffer (EMPIRICAL: the SPORT to DAC mapping of those descriptors is not decoded, A04).
21. **FX2's output goes into FX1.** `DM(0xC03D7)` of FX core 2 is `0x0A0B00C8` (ping) or `0x0A0C0248` (pong) in the run (`DM(0xC03D0..) = 01234567 cafebabe 0 28300830 000c0180 000c0270 000c0230 0a0b00c8`, dumped). Word address `0x0A0B00C8` = byte `0x282C0320` = **Core 1's `DM(0xB00C8)`**, and `0x0A0C0248` = Core 1's `DM(0xC0248)`. With FX1's receive set `0xB003C` / `0xC01BC` (ping/pong, listing `0x2425AC..0x2425E4`) these are strip `+0x8C` in both sets (`0xB003C + 0x8C = 0xB00C8`, `0xC01BC + 0x8C = 0xC0248`). So FX core 2 writes its 4 stereo frames (8 words) straight into FX1's strip `+0x8C..+0x93`, the words that the sensitivity scan finds in both programs (addendum 1 to 4). **The host is FX core 1's output alone, and it contains FX2.** The LLE's `fx1 -> fx2` and `fx2 -> host` routes are the wrong way round for this path: FX2 should feed FX1's `+0x8C` and only FX1 reaches the host (the host hash already equals FX1's in every run).
22. **Duplicating the lane at `+0x8C` is small.** `NS4_LLE_FX_DUP=0x68,0x8c` (the lane frames also at `+0x8C`; a probe, FX2 not modelled): B3 host peak -23.8 to -20.7 dBFS (+3.1 dB), Vox -33.0 to -32.5 (+0.5 dB). A unity copy cannot close 21 dB, so FX2 would have to add gain on hardware (EMPIRICAL; FX2's own chain is inert in the LLE).
23. **B3 lane RMS (the row asked for).** PNO core 1 output over the last three quarters of 12,000 ticks: B3 peak -15.2, RMS **-24.2** dBFS; Vox peak -23.7, RMS -35.0. Host WAV RMS -29.7 (B3) and -43.7 (Vox), i.e. in DAC terms (+6.02) -23.7 and -37.7: lane to DAC is +0.5 dB on B3 and -2.7 dB on Vox, against the master `2 x 0.1866` = -8.6 dB for a unity path. B3 native final RMS is -19.5, so B3 also needs about +4.7 dB beyond a lane-equal path; Vox needs +17.5 dB (native final -20.2 against -37.7).

Open: what feeds FX core 2 on hardware (its input `DM(0xC0180)` is also a transmit source in the lists `0x28300600 / 0x28B00600 / 0x28300650 / 0x28B00650`, which FX image receives them is not decoded), then an opt-in route FX2 to FX1 `+0x8C` once FX2 runs; the SPORT and DAI routing of the `0xC0430` list.

## Round 47 addendum 8: FX2 writes zeros into FX1 once routed; channel correction of the lane numbers

Checked 2026-12-05. Sources: `NS4_LLE_CORE_ALIAS=pno1:pno2,fx2:fx1:0A000000` (the existing link with base `0x0A000000` = Core 1's `DM(w)` as seen from Core 2), `NS4_LLE_DM_DUMP` of `fx1:c0248`, `fx1:b00c8`, `fx2:c0180`, `fx2:a0b00c8`, FX loader lists (addendum 7), 12,000 ticks `pno-key`, route + install, B3 `C:/tmp/lledir5` and Vox `C:/tmp/voxrun`. Question: what feeds FX2 and what it adds to `+0x8C`, and which term the native total has beyond the lane.

Findings:
24. **FX2 writes into FX1 once the window is linked, and writes zeros.** `fx2:fx1:0A000000` forwards the FX2 stores at `0x0A0B00C8..` into FX1's `DM(0xB00C8)`; both FX1's `0xB00C8..` / `0xC0248..` and the FX2 output block stay all zero in B3 and Vox, and the host hashes do not move (B3 `1bb50d7b350d2242`). FX2's input block `DM(0xC0180)` holds the (small) frames the default `fx1 -> fx2` route puts there (B3 first word `0xBA03B687`), so FX2 computes zero from a nonzero input: its stage chain is the inert stub (rounds 19 to 23), not the transfer. The link is an opt-in data item (no code or default route changes); [lle-engine](../specs/lle-engine.md) names it.
25. **What feeds FX2 on hardware is not decoded.** In the loader lists Core 2's own `0xC0180` (12 words) and Core 1's `0xC0180` (8 words) are *transmit* sources (`0x28B00600`, `0x28300600`, CFG `0x44225`), not receive targets; the receive lists of Core 2 are the SMP frames (`0x28B008D0/F8`), `0x28B009C0` and `0x28B00A60` (21 words), `0x28AC03C0` and `0x28AC0460`. So the LLE's `fx1 -> fx2` route writes a block that no loader list receives; the real source of FX2's input and what it computes remain open (needs the SPORT/DAI slot order of the TDM lists).
26. **Correction of the lane and host rows (channels).** Addendum 6 and 7 levels were taken on the left channel. Over the last three quarters of 12,000 ticks (peak / RMS dBFS, EMPIRICAL):

| signal | L | R | mono mix (the comparison tool's `to_mono`) |
|---|---|---|---|
| B3 lane (PNO1 output) | -15.2 / -24.2 | -14.5 / -22.4 | -14.9 / -23.3 |
| Vox lane | -23.7 / -35.0 | -18.6 / -30.9 | -23.1 / -36.1 |
| B3 host (x) | -24.4 / -33.5 | -23.8 / -31.8 | -24.1 / -32.7 |
| Vox host (x) | -38.0 / -49.5 | -33.0 / -45.5 | -37.5 / -50.7 |

On the mono mix, B3 lane to host is -9.4 dB RMS and Vox -14.6 dB (master `0.1866` = -14.6 dB), i.e. **Vox is a unity path** and B3 has 5.2 dB more; in DAC terms (+6.02) the Vox host is -44.7 and the B3 host -26.7 RMS. Against the native mono finals (-19.5, -20.2) the LLE is 7.2 dB (B3) and 24.5 dB (Vox) short in RMS, and the Vox lane (-36.1) is 2.7 dB under the native lane (-33.4, vox-level-fw). The Vox host figure of addendum 6 (-41.8) was a different window and channel; the table above supersedes it. The window and the unit of the native renders are not recorded here, so the absolute gap carries a few dB.
27. **Other layers.** In the `pno-key` runs only PNO core 1 is driven (`pno2`, `fx2` silent; ORG, SY and SMP are not booted in this scenario). Whether the native Vox J3 render includes layers that the LLE run lacks (a second organ voice, Leslie, SY or SMP layers) is not decided here.

Follow-ups: decode which TDM list feeds FX core 2 and its stage rows; read the program's layer set (ARM edit parameters of Vox J3) and the native render's configuration; then re-measure B3/Vox on one window and channel convention shared with `compare_core_lle.py`.

## Round 47 addendum 9: one window and channel convention; native against LLE redone; layers

Checked 2026-12-05. Sources: `ns4 render-patch` on the factory entries `Program/Bank A/Vintage Vox J3.ns4p` and `B3 Old Forest.ns4p` (note 60, velocity 100, `--frames 24000 --hold 12000`), `ns4 inspect --json` of both, the LLE runs of addenda 6 to 8 (`pno1:pno2`, `pno2:c0000:fx1:2`, `FX_INSTALL=1000,25`, 12,000 ticks), `C:/tmp/alias/held.py` (scratch), [organ-vox-level](organ-vox-level.md). Question: which window and channel to use for every number, the native against LLE rows under it, and which layers the native has that the LLE run lacks.

**Convention (from now on, also written into `tools/compare_core_lle.py`):** mono mix of the channels; RMS over the held window 0.0875 to 0.2375 s after the note-on (native) or after the first sound (LLE, first sound at 0.0625 s); peak over the whole file; LLE host words `x` are quoted as `x` and in DAC terms (`x` + 6.02 dB). Earlier whole-file figures (addenda 5 to 8) include 62 ms of silence before the key and the release (3 dB less RMS) and were partly left-channel only: they are superseded by this table. EMPIRICAL.

| | lane (PNO1) held RMS | LLE host `x` held RMS | LLE host, DAC terms | native default render | native `--firmware-all --firmware-routing` | gap, DAC vs native `all` |
|---|---|---|---|---|---|---|
| B3 Old Forest | -20.5 | -29.8 | **-23.8** | -17.6 | **-16.7** | 7.1 dB |
| Vintage Vox J3 | -33.5 | -48.0 | **-42.0** | -21.1 | **-21.1** | 20.9 dB |

(Peaks over the file: native B3 -9.8 / -8.5, native Vox -4.8 / -4.4; LLE host `x` -24.1 and -37.5.) The Vox lane (-33.5) equals the native chain lane of organ-vox-level (-33.45), so the lane is right; lane to host is -14.5 dB (the master 0.1866 alone), lane to DAC -8.5 dB.

**What the native level means.** The native Vox render at default flags is `+10.5` dB above the hardware clips (organ-vox-level s3, `organ_vox` confirmed notes), and its `chain` variant is 6.0 dB below them. So the native Vox reference of -21.1 is itself uncertain by about 10 dB and a third of the Vox gap is the native overshoot, not the LLE: against a clip-calibrated native (-21.1 - 10.5 = -31.6) the Vox LLE is about 10 dB short, the B3 row does not have a clip calibration at hand. `--tone-source vox` with the same flags gives -41.4 held, 20 dB lower, i.e. the default tone source of `render-patch` for this program is not the Vox bank of the calibration.

**Layers.** `ns4 inspect --json`: Vox J3 has `section_enable_i = 4`, `section_enable_ii = 0`, organ model Vox, layer A only (`layer_b_enabled` false), rotary off, vibrato off, percussion off, split off; its piano A and synth A layers read `enabled true` in the decode with piano `White Grand XL 6.3`, but a copy with both set to `false` renders the same -21.1 held (converted through `ns4 convert --to-ns4p`, 3 renders), so the native Vox J3 is the organ alone and the LLE run lacks no layer (EMPIRICAL; an edited copy that is silent for B3 shows that the JSON round trip does not preserve every B3 field, so the same test on B3 is not conclusive). B3 Old Forest has `section_enable_i = 5`, `section_enable_ii = 2`, split on (zone 1 only, note 60 inside), **organ layers A and B both enabled with layer B an octave up**, piano A and synth A flagged enabled; the LLE `pno-key` run drives only PNO core 1 (`pno2`, `fx2` silent, ORG/SY/SMP not booted), so whether its lane contains layer B and whether the piano or synth layer sounds in the native B3 render is open (the B3 7.1 dB gap may include a layer B).

Follow-ups: render the native B3 organ layers separately (a non-lossy edit path, or `store-program` flags) and compare layer B against the lane; decide the hardware reference level for the native (clip calibration) before quoting a Vox gap.

## Round 47 addendum 10: native B3 layers by lossless edit; LLE against the hardware clips

Checked 2026-12-05. Sources: `ns4 backup --extract` of `Program/Bank A/B3 Old Forest.ns4p`, one-byte patches of that file (below), `ns4 render-patch` (note 60, velocity 100, `--firmware-all --firmware-routing`), `tools/emu_vs_hw.py` clip offsets from [organ-vox-level](organ-vox-level.md) s3 (YouTube clips of the demo video, `docs/research/data/emu_vs_hw_segments.json`), the held-window convention of addendum 9. Question: does the native B3 render contain layer B (or piano or synth), and how far is the LLE from the hardware clips.

Findings:
28. **The JSON round trip is lossy, a byte patch is not.** `ns4 inspect --json` then `ns4 convert --to-ns4p` zeroes `kb_zone` entries (6, 5, 5, 5, 5 to 0), `location_index`, the name and the three `synth_sustain` flags (88 of 868 bytes differ), so the converted B3 file renders silent at note 60. Instead the flag byte was found by converting an edited and an unedited JSON and diffing the two outputs (one data byte plus the 4-byte checksum, bytes 24 to 27), then copying only those bytes into the original extracted file; the render does not verify the checksum. Bytes: organ layer A enable at file offset 94 bit 5 (`0x67` to `0x47`), layer B at offset 94 bit 6 (`0x67` to `0x27`), piano A at 229, synth A at 376. EMPIRICAL (the A-off patch silences the render, which proves the offset).
29. **Native B3 Old Forest at note 60 is organ layer A only.** Patches that disable organ layer B, piano A or synth A leave the render bit for bit at RMS `0.1061` (identical to the unedited file); disabling organ layer A gives `0.0000`. So layer B (an octave up) and the piano and synth layers flagged enabled in the decode do not sound for this note in the native render (the split zone or section mask routes them away), and the LLE lacks no native layer for B3 either, native B3 and Vox J3 are both organ A alone.
30. **LLE against the hardware clips** (held window, mono, DAC terms; the clip offsets are native-minus-clip RMS over the clip segments, so the clip-equivalent level of the native render is the native held RMS minus that offset; EMPIRICAL, YouTube audio, dense notes against one note, and the B3 clip plays `B3 Chords n Solo`, not Old Forest):

| | native render used | native held RMS | clip offset | clip-equivalent | LLE host (DAC) | LLE minus clip |
|---|---|---|---|---|---|---|
| B3 | `--tone-source b3wheels --firmware-routing` (the variant of the clip row) | -26.5 | +0.9 | -27.4 | -23.8 | **+3.6 dB** |
| Vox J3 | default | -21.1 | +10.5 | -31.6 | -42.0 | **-10.4 dB** |

Reading: against the hardware clips B3 is not short (3.6 dB over, within the spread of the clips, about 2 dB per velocity and the program mismatch), and Vox is about 10 dB short. The 7.1 dB B3 gap of addendum 9 was against a native default tone source that is itself 10 dB over the clips. So the remaining level problem is Vox only: the lane matches the native chain lane (-33.5 against -33.45), lane to host is the master alone (-14.5 dB), and 10 dB is still missing between the lane and the DAC on Vox (an FX2 or chain term the LLE does not run, or the second Vox unit stage whose gates the program closes, addendum 5). A single-note hardware recording has been requested but is not available; the existing clips are the only hardware reference for now.

Follow-ups: for Vox decide whether the 10 dB is in the lane (clip `chain` variant is 6 dB under the clips, so the lane may be 6 dB low before FX) or downstream: compare `chain` lane (-37.8 held, organ-vox-level s2) with the clip-equivalent (-31.6).

## Round 47 addendum 11: the Vox 10 dB split into contributions

Checked 2026-12-05. Sources: `docs/research/data/piano_events__zksT69H30c.json` sliced to the Vox clip (`at_s` 2360, 11 s; `tools/midi_events.py`), `ns4 render-patch --events` and single notes (default flags, Vintage Vox J3), `lle_golden --scenario fx-chain` on `C:/tmp/voxrun`, [organ-vox-level](organ-vox-level.md) s2 and s3, [piano-receiver-scale](piano-receiver-scale.md) s5.1. Held-window convention of addendum 9. Question: how much of the Vox LLE-vs-clip gap (-10.4 dB, addendum 10) is the clip's notes, the master volume, or the native `chain` gap.

Findings:
31. **Clip notes and velocity: no contribution.** The clip segment has 59 transcribed events, 35 to 59 velocity (median 44), keys 39 to 69, mean polyphony 1.68 and at most 6. A native single note at velocity 44, 100 and 127 renders the same held RMS (-21.1 dBFS, three renders): the organ level does not depend on velocity, so the harness velocity 100 is not a difference (native; the LLE `pno-key` velocity is fixed at 100 and was not varied). The native replay of the segment reads -17.7 whole-file RMS against -21.1 held for one note, +3.4 dB of density; that density is inside the clip offset of addendum 10 (native replay minus clip, +10.5), so it cancels in the clip-equivalent single-note level (-31.6) and adds nothing to the gap. EMPIRICAL.
32. **LLE chords add more than the native ones.** Three keys (48, 60, 67, `fx-chain`): LLE lane -26.0 held against -33.5 for one key (+7.5 dB), LLE host `x` -40.6 against -48.0 (+7.4 dB); native Vox -15.6 against -21.1 (+5.5 dB). So a chord closes nothing for the LLE: for several keys the LLE would gain about 1.9 dB more than the native, in the direction of a smaller gap by at most about 1 dB for the clip's mean polyphony (EMPIRICAL, three keys only).
33. **Master volume cannot add level.** `DM(0xB6518) = (volume / 127)^2 * TABLE[knob]` with `TABLE[127] = 1.0`: the value 1.0 the LLE uses is the maximum, a lower panel volume only reduces. Contribution 0 dB upward (VERIFIED, piano-receiver-scale s5.1; the start-up event itself stays ASSUMED).
34. **Swell word: +4.15 dB.** The LLE lane carries the boot swell word `0.6199 = (100 / 127)^2` (expression pedal 100, organ-vox-level s2). With the pedal at 127 the word is 1.0, +4.15 dB. This reproduces the native `chain` variant, which uses a neutral swell: -42.0 + 4.15 = -37.85 dBFS held against the recorded `chain` -37.84. So the LLE and the native `chain` are the same level once the pedal is the same (EMPIRICAL, one program).
35. **The native `chain` gap exists in the native too.** `chain` is 6.0 dB (confirmed notes) and 6.8 dB (Transkun stream) under the clip. Of the LLE's -10.4 dB: 4.15 dB is the swell word of finding 34 and 6.2 dB is the same residual the native `chain` has (the clip at -31.6 against `chain` at -37.84), i.e. a term between the verified lane/DAC path and the recording that neither engine produces: the program's FX (Twin amp, Mod 2, reverb), the performer's pedal and volume, or the recording gain (organ-vox-level calls the fit `K`). It is not specific to the LLE.

| contribution | dB |
|---|---|
| clip notes, velocity, polyphony | 0 (cancels; LLE chords at most 1 dB the other way) |
| master volume word | 0 (1.0 is the cap) |
| swell word (pedal 100 against 127) | +4.15 |
| residual shared with the native `chain` | +6.2 |
| total of the Vox gap | 10.4 (= 4.15 + 6.2 + 0.05 rounding) |

Follow-ups: whether the clip's expression pedal is at 127 (the transcribed events carry a pedal list `pedal` in the stream) would settle the 4.15 dB; the 6.2 dB needs the FX of the real program (the gated Vox unit stage, addendum 5, and FX2, addendum 7) or a single-note recording.

## Round 47 addendum 12: the swell pedal through the ARM, and the final status of the level work

Checked 2026-12-05. Sources: new opt-in `NS4_LLE_CC=CC:VALUE:TICK,...` (`golden/cc_inject.rs`, 2 tests; channel 0 control changes into the event script, through the ARM MIDI path like a note), `lle_golden --scenario pno-key --ticks 12000` on `C:/tmp/voxrun` and `C:/tmp/lledir5`, route + install, controller at tick 800 (before the note at 1,500), held-window convention of addendum 9. Question: what the real pedal words do to the lane, and where the level work stands.

Findings:
36. **CC 4 is the swell pedal in the firmware and moves the lane exactly as the swell law says.** Vox lane held RMS (dBFS): no CC -33.45; `4:127` **-29.30** (+4.15 dB); `4:64` **-41.20** (-7.75 dB). The swell word law `520 v^2 / 2^23` gives 0.6199 (v = 100), 1.0 (v = 127, the sender's special case), 0.2539 (v = 64): +4.15 dB and -7.75 dB, matching to 0.01 dB. The host `x` follows the lane (-48.04, -43.88, -55.79). The ARM posts differ by a handful of words (pno1 32,861 against 32,841). VERIFIED (run through the firmware).
37. **CC 11 does nothing for the organ lane** (127, 64 and a two-step trace leave lane and host unchanged: -33.45 / -48.04 on Vox, -20.45 / -29.81 on B3), so CC 11 is not the swell in this program (ASSUMED name "control pedal" in `lle_io::Pedal::Control` is not the swell). **CC 7 (volume) at 64** lowers the lane to -45.98 (-12.5 dB, `(64 / 127)^2` is -11.9 dB), so the master volume reaches the organ lane too.
38. **So the 4.15 dB of addendum 11 is the pedal position, not a missing stage:** with the pedal at 127 the LLE Vox host (DAC) reads -42.0 + 4.15 = **-37.85** against the clip-equivalent -31.6, 6.3 dB short; the pedal position of the clip performance itself is not in the stream (its `pedal` list is the sustain pedal, 127 / 0 toggles) and stays ASSUMED (127).

**Final status of the level work (held window, mono, DAC terms; EMPIRICAL unless stated):**

| Step | B3 Old Forest | Vox J3 | Tag |
|---|---|---|---|
| LLE lane (PNO1 held RMS) | -20.5 | -33.5 (= native chain lane -33.45) | VERIFIED (run, organ-vox-level test) |
| lane to host `x` (master 0.1866, route + install) | -9.3 | -14.5 (unity otherwise) | VERIFIED |
| host `x` to DAC word (`fix(clip(2 x))`) | +6.02 | +6.02 | VERIFIED (listing and run) |
| LLE host in DAC terms | -23.8 | -42.0 | EMPIRICAL |
| native render, default | -17.6 (`all`: -16.7) | -21.1 | EMPIRICAL |
| native minus clip (emu_vs_hw offset) | +0.9 (`b3wheels` + routing; clip plays Chords n Solo) | +10.5 | EMPIRICAL (YouTube clips, dense notes) |
| clip-equivalent single note | -27.4 | -31.6 | EMPIRICAL |
| **LLE minus clip** | **+3.6** | **-10.4** | EMPIRICAL |
| of which swell word (pedal 100 against 127) | 0 (B3 path same word, not separated) | 4.15 (CC 4 = 127 on the ARM path) | VERIFIED |
| of which residual shared with the native `chain` (6.0 under the clips) | not measured | 6.2 | EMPIRICAL |
| clip notes, velocity, polyphony, master volume cap | 0 | 0 | EMPIRICAL / VERIFIED |
| missing layers in the LLE run | none (organ A only) | none (organ A only) | EMPIRICAL |
| pedal position of the clip performance | 127 | 127 | ASSUMED |

What is left: the Vox 6.2 dB residual (program FX of the real chain, FX core 2 inert in the LLE, the gated unit stage; or the recording), FX core 2's hardware input, and the pedal position of the clip. No default changed in this work; every aid (`NS4_LLE_PC_TRACE`, `NS4_LLE_DM_RWATCH`, `NS4_LLE_CC`, the core alias with base `0x0A000000`) is opt-in.

## Round 47 addendum 13: why FX core 2 is inert, and what it does once fed

Checked 2026-12-05. Sources: `core1_l2.bin` of the FX dump (loader lists), the FX core 2 listing (`0x1211E3` entry, buffer select `0x242540..0x2425A8`, input stage, output stage `0x244E6A..0x244EF4`), the runs below. Question: what feeds FX2 on hardware, why its stage chain is inert, and how much of the B3 +3.6 dB and the Vox 6.2 dB residual it explains.

Why it is inert (VERIFIED by DM dumps, 9,000 ticks, B3):

| Block | Content in the LLE |
|---|---|
| FX2 `DM 0xC0180` (written by the default fx1 to fx2 route) | nonzero lane-sized frames |
| FX2 strip `DM 0xC01BC..` (`+0x68`, `+0x6C`, `+0x70`, ...), `0xC0270`, `0xC01A8`, `0xB0000` | zero |

FX2 does not read `0xC0180` as audio: its input stage reads its own strip through `I3 = DM(0xC02C5)` (`0xC01BC` or `0xB003C`, ping and pong) and uses `0xC0180` only as the base of its `0xC01A8` transmit block. The route fills the wrong block, so the stage reads zeros and the output accumulators `0xC27E2` / `0xC27D2` stay at 0 (its input is "nonzero" only in the block it never reads).

What the loader can feed (VERIFIED, the 36 FX list entries in `core1_l2.bin`; core 2 has no list of its own): receive lists `0x28B008D0` / `0x28B008F8` (sampler frames, FX2 `0xC0234` / `0xC023E` = strip `+0x78` / `+0x82`, 10 words each), `0x28B009C0` (`0xC0270` = `+0xB4`, 21 words), `0x28B00A60` (`0xC0298` = `+0xDC`, 21 words), and the pong set `0x28AC02D0` / `02F8` / `03C0` / `0460`. No receive list lands on strip `+0x68..+0x70`; the 2D piano lists (`0x283006F0` ...) land on core 1 only. The slot order of the serial lanes that would put a lane block on FX2 `+0x68` is not in the loader image. So FX2's hardware input for the organ lane is still unidentified (OPEN); organ-only programs may give FX2 no organ input at all.

Experiment (opt-in, existing switches only, no code change): feed FX2's strip as FX1's is, and forward its window stores into FX1.

```
NS4_LLE_CORE_ALIAS=pno1:pno2,fx2:fx1:0A000000
NS4_LLE_STRIP_TX=pno2:c0000:fx1:2,pno2:c0000:fx2:2
```

Held-window convention (mono, 0.0875 to 0.2375 s after first sound 0.0625 s, DAC = host x + 6.02 dB):

| Run | B3 host x / DAC | Vox host x / DAC |
|---|---|---|
| FX2 inert (addendum 12) | -29.8 / -23.8 | -48.0 / -42.0 |
| FX2 fed with the lane | -17.9 / -11.9 | -32.0 / -26.0 |
| FX2 output alone | -20.4 | -33.5 |
| lane | -20.5 | -33.5 |
| clip-equivalent | -27.4 | -31.6 |

FX2 acts as a pure copy of the lane at lane level (normalised cross-correlation 1.000 B3, 0.998 Vox, lag 5 samples, spectral diff/energy equal to the lane's: no tone change). It carries no gate and no master gain (FX1 applies the smoothed unit gate and about 0.1866).

Result: FX2 fed at unity does not explain the residual, it overshoots. B3 goes from 3.6 dB over the clip to +15.5 dB over; Vox from 10.4 dB under to 5.6 dB over. The missing piece is the gain on the FX2 path (its own gate or send level), which would have to be -15.5 dB for B3 and -5.6 dB for Vox: not one constant, so the feed (which block, what scale) is the open item, not FX2's code. Without a hardware single-note capture or the real strip words, FX2 is not accepted as the explanation of either residual (EMPIRICAL, one lane feed, ASSUMED block 2).

Next: capture or derive FX2's strip words from the loader's serial slot order, or measure FX2's output gain stage on hardware.

## Round 47 addendum 14: the ARM tells FX core 2 nothing about the program; the Vox 6.2 dB is not program FX

Checked 2026-12-06. Sources: new opt-in `NS4_LLE_ROUTER_STATS=1` (counts of ARM messages per chip and core), the addendum 13 runs, `ns4 store-program --organ-fx off` plus `ns4 render-patch` on Vintage Vox J3 (`--organ-level chain` and `firmware`, note 60, velocity 100, held window), the Vox program words. Question: what feeds FX core 2 on hardware, what sets the gain on its path, and whether program FX, performer pedal or volume explain the Vox 6.2 dB.

Findings:
36. **The ARM does address FX core 2, but only at boot.** Messages delivered to FX core 2 in a 12,000 tick `pno-key` run: 2,765 on B3 and 2,765 on Vox (identical), all by pass 106 (`posts` files of addendum 13: last pass 106). FX core 1 receives 5,741 (B3) and 4,390 (Vox) and keeps receiving after pass 200 (2,235 on B3: the program recall). So the recall of the program does not reach FX2 in this stream: its gate and send words stay at their boot values and no serial slot order is needed to explain "no program level on FX2". The FX2 gain on the organ path is not set by the program (EMPIRICAL, two programs).
37. **What FX2 reads is still unknown.** The loader lists (addendum 13) and the router give no path that fills strip `+0x68` of core 2. With no program message, no list entry and no gain word reaching FX2, the simplest reading is that on an organ-only program FX2 carries no organ lane (OPEN, ASSUMED). A single-note hardware capture with FX2 audible would settle it; none exists.
38. **Program FX do not close the Vox residual, they move it the wrong way.** Native Vox J3 (Mod 2 type 6, Twin type 289 with drive 1.10 and bass -3 dB, delay mix 0.16, reverb 0.24, rotary off), held RMS, one note:

| render | FX on | `--organ-fx off` | difference |
|---|---|---|---|
| `--organ-level chain` | -39.3 | -37.4 | -1.9 dB |
| `--organ-level firmware` | -28.2 | -26.2 | -2.0 dB |

The native program FX lower the held level by about 2 dB; they cannot add the 6.2 dB. (The recorded chain figure of addendum 11 is -37.84 with swell neutral; this re-render reads 1.5 dB lower on the same flags, EMPIRICAL, same order.) Which of the native FX stages is right in level is not verified; the native amp gain is a model, so a hardware amp gain above the native one would still fit (OPEN).
39. **Performer terms: nothing left.** Master volume cannot add level (finding 33), the swell word is the 4.15 dB of finding 34, velocity does not change the organ level (finding 31). The 6.2 dB remains the residual shared with the native `chain`.

Result: FX core 2 is not shown to be the explanation (in this stream it is told nothing about the program, and the unity feed tested in addendum 13 overshoots; another feed or gain on the hardware path stays open), program FX do not add level in the native model (the hardware amp and Mod 2 gain stays open), and the performer terms are spent. What remains: the real amp and Mod 2 gain on hardware, the clip's recording gain, or the native-minus-clip offset used to build the clip equivalent. All three need a single-note hardware capture of the amp-on program and of the same program with the amp off, with the same recording settings, and a recording-gain reference independent of the clip (the clip's own gain also needs one) to separate the native-to-clip offset from the clip gain.
