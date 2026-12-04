# SHARC core facts: SRCU swap, PC stack overflow, FADDR/DADDR, SIMD STKYy (21489, 21571)

Checked: 2026-12-01.
Sources: CCES 2.12.1 simulators through `TpsdkServer` (ADSP-21489 Simulator, ADSP-21571 Cycle-Accurate-Sim), `docs/research/sharc-seq/gen_corefacts_probe.py` (modes `facts`, `ovf`, `ovf2`; `--plus` for the 21571), fixtures and dumps `corefacts_*` and `corefacts21_*`, PRM text for `MODE1.SRCU`. Check: `crates/nord-sharc/src/core/corefacts_measured.rs`. No vendor code or bytes are in the repo (D20, D128): the fixture is the machine code of our own probe.
Question: do the four model assumptions of bean `ns4-1m9v` hold: (1) `MODE1.SRCU` swaps the multiplier result registers, (2) an overflowing PC stack push is lost and `PCSTKP` reads 31, (3) `FADDR`/`DADDR` read equal to the pc, (4) STKYx pairs with STKYy in SIMD moves?

## Method

* `gen_corefacts_probe.py <dir> facts|ovf|ovf2|...|vec [--plus]` writes `<mode>.asm`, `.c`, `.json` (names). Build `cc21k -proc ADSP-21489|ADSP-21571 -si-revision any -g -O0`, run `sim_run.py x.dxe --count N --exit _probe_exit [--out 0xB2000] [--target 21571]`. On the 21489 build the asm defines `_out` while the C runtime also has a symbol `_out`, so pass `--out 0xB2000` (the first one in `elfsyms`).
* `facts` (101 words): SRCU rows, FADDR/DADDR/PC reads, STKY pairing. `ovf` (36 words): 33 `PUSH PCSTK`. `ovf2` (71 words): 33 nested `CALL`s, then 34 `r0 = pcstk; pop pcstk`.
* The 21489 `facts` run (0.1 s) is replayed on the Rust `Core` by `corefacts_measured.rs`; the 21571 `facts` run (`corefacts21_measured.txt`) gives the same SRCU and STKY words as the 21489.

## Findings

| # | Fact | ADSP-21489 simulator | ADSP-21571 simulator | Model before | Now |
|---|---|---|---|---|---|
| 1 | `SRCU` set: `MRF` and `MRB` names address the other physical file (multiplier writes, accumulate reads, direct register reads) | yes, all 4 forms (`mrf +=`, `mrb +=`, `r = mrf + ..`, `mrf = ..`) | identical words | already swapped on the toggle in `banks.rs` (the comment in `multiplier.rs` said "ignored": stale) | VERIFIED |
| 1b | The exchange takes effect one instruction after the toggle: a multiply or a read of `MR0F` directly after `BIT SET/CLR MODE1 SRCU` still uses the old naming; with one NOP in between it uses the new one (`srcu.lat0..3`, `srcu.rd0..3`) | yes | identical | applied at once | **open**, recorded below |
| 2 | 33 nested CALLs / PUSHes | the simulator halts with an error on the 31st entry (`ovf`: `PCSTKP` 1..30, then nothing is stored; `ovf2`: nothing stored): nothing measurable | no halt: `PCSTKP` stays 30 for pushes 31..33, STKY gains only `PCFL` (`0x05200000` = bits 21, 24, 26), no overflow bit; the first 30 return addresses are kept (pops return calls 0..28 and the call from `start`), the newest 4 are lost | pushes lost, `PCSTKP` reads 31 | SHARC+: pushes lost, `PCSTKP` 30 (VERIFIED, fixed); 21489: ASSUMED stays |
| 2b | `PCSTK` read with the stack empty | `0xFFFFFF` (`stack_measured.rs`) | `0x7FFFFFFF` (`ovf2` pop30..33, 4 pops past empty) | `0xFFFFFF` | SHARC+ `0x7FFFFFFF` (VERIFIED, fixed) |
| 3 | `FADDR`, `DADDR` read in straight-line and delay-slot code | `DADDR` = address of the instruction two ahead of the reader (straight line; the delayed-branch row reads the jump target); `FADDR` = reader + 11 short words in straight line (not an instruction boundary), +7 in a delay slot; `PC` read = own address (model right) | `DADDR` 5 instructions ahead, `FADDR` reader + 24 / + 21 short words (depends on the code); `PC` own address | all three read the pc | **open**: values are a function of the fetch pipeline, not modelled; model unchanged (ASSUMED stays, comment now says it is wrong) |
| 4 | SIMD `stky = r3` writes STKYx from `r3` and STKYy from `s3`; `r5 = stky` loads `r5` = STKYx and `s5` = STKYy; `s6 = stky` loads `s6` = STKYx and `r6` = STKYy | all 7 STKY words as modelled | identical words | ASSUMED | VERIFIED on both |

## SOVFI on an overflowing CALL (21571, measured 2026-12-01)

Modes `ovf3` to `ovf6` of `gen_corefacts_probe.py` (`--plus`), dumps `corefacts_ovf3..6_measured.txt` and `*_names.json`. `SOVFI` is masked by default (`IMASK` 0x18).

| Probe | Result |
|---|---|
| `ovf3`: 34 nested CALLs, IRPTL/STKY/PCSTKP/IMASK at every level from 27 | `IRPTL` 0 up to 29 entries; from the 30th entry (`PCSTKP` 30, `PCFL` set) `IRPTL` = `0x80` and stays. SOVFI is bit 7 here, not bit 3. The 31st to 34th entries change nothing visible. |
| `ovf3`: unwind with 35 RTS | The deepest level falls through into `ret34`; its RTS returns to `ret28` (the 30th stored address), then `ret27` .. `ret0`: the four lost addresses are skipped, flow ends at the caller. No fault. |
| `ovf4`: 17 `push sts` | `IRPTL` = `0x80`, `STKY` SSOV set: the status stack overflow uses the same bit. `bit clr irptl 0x80` / `0xFFFFFFFF` / `irptl = 0` do not clear it while the status stack is overflowed. |
| `ovf6`: `PUSH PCSTK` 29, 30, 31, 32, clears, pops | 29: `IRPTL` 0. 30: `0x80`. `bit clr irptl 0x80` while full: stays `0x80`; 31st and 32nd push: `0x80`. After popping to empty, the clear works (0); refilling to 30 latches again; pop one and clear works; the 31st push after refill latches. So the latch follows "stack full" and cannot be cleared while full: an overflowing push adds nothing observable. |
| `ovf5`: C runtime handler through `adi_int_InstallHandler(ADI_CID_SOVFI)`, SOVFI unmasked | The handler ran once, at the 30th entry (`isr_count` 1 at the end); the interrupt entry then disturbs the PC stack (`PCSTKP` reads 0 afterwards) so the rest of that run is not a clean overflow measurement. |

Answer to the open item of bean `ns4-1m9v`: **yes**, the 21571 raises SOVFI (and takes it when unmasked), but when the stack becomes **full** (30 entries), not at 29, and the overflowing push itself adds no separate latch. `push_return` keeps `raise_interrupt(3)` on the overflowing push (the latch is level-held while full) and now latches at 30 on SHARC+ (29 stays on the 21489, ASSUMED). The 21489 simulator halts at the 31st entry, so it cannot be probed. Checks: `corefacts_measured::sharc_plus_sovfi_latches_when_the_pc_stack_becomes_full`, `sharc_plus_rts_after_an_overflow_returns_to_the_thirtieth_stored_address`, `stacks::tests::sharc_plus_latches_sovfi_at_thirty_entries_not_twenty_nine`. Note: the probe's clears (`bit clr irptl`) in `ovf3` are no-ops while the stack is full.

## Implications

* (1) No behaviour change for firmware that separates the toggle from the multiplier by a NOP or any instruction that is not an MR access (every image checked uses `MODE1` bit sets that way: not audited per site). The one-instruction latency is the same on both simulators and probably also applies to the register file swap bits (`SRRFH/L`, not probed here). The interpreter, uop, JIT and AOT engines all apply `MODE1` writes at once (`banks.rs::set_mode1`); a deferred application needs one hook in each, so it is left as a follow-up. `corefacts_measured.rs` pins the divergence (two tests: all other words match, and the listed rows still differ).
* (2) `push_return` keeps `pc_overflow` false on `sharc_plus` cores, so `PCSTKP` stays 30 and `PCSTK` reads `0x7FFFFFFF` when empty there. Unit tests: `stacks::tests::sharc_plus_*`, `corefacts_measured::sharc_plus_pc_stack_overflow_matches_the_21571_simulator` (replays the 33 calls). The 21489 behaviour (`PCSTKP` 31) stays ASSUMED: its simulator cannot show it. Whether the real 21489 silicon matches the 21571 is unknown.
* (3) `sysregs.rs` still returns the pc; the comment records the measurement.
* (4) The ASSUMED tags in `reg_moves.rs` and `moves.rs` are now VERIFIED for the register-move form. The memory-store form (`DM(a) = STKY` in SIMD) is still only seen with M0 stores.

## Follow-ups

* One-instruction `MODE1.SRCU` (and register-file swap) effect latency in all four engines, with a probe for `SRRFH/L` and `BIT SET MODE1 PEYEN` neighbours first (OQ37).
* `FADDR`/`DADDR`: model the fetch pipeline only if firmware reads them (`sharc-run --skips` shows no firmware use so far); otherwise leave.
* Done (bean `ns4-zjtq`): SHARC+ cores now use the 2157x vector numbering (`VectorMap::Sharc215`, [sharc-interrupt-vectors.md](sharc-interrupt-vectors.md)). `SOVFI` is vector 7 = `IRPTL` bit 7 on a `sharc_plus` core (VERIFIED: `corefacts_measured::sharc_plus_sovfi_latches_when_the_pc_stack_becomes_full` now compares `IRPTL` bit for bit with the simulator dump, `0x80`). The 214xx cores keep vector 3. Mode `vec` then measured the latch bit of the timer (11, 22), `CB7I`/`CB15I` (5, 21) and the four arithmetic exceptions (23..26) and that every `IRPTL` bit 2..31 can be latched by software: all equal the 2157x map, `corefacts_vec_measured.rs`.
