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
