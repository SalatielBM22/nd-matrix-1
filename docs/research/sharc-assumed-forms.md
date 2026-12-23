# `ASSUMED` SHARC forms and the cycle clock (audit rows A14, A15)

Checked: 2026-12-22 (bean `ns4-llaa`). Sources: CCES 2.12.1 ADSP-21571 cycle-accurate and ADSP-21489 simulators, the five DSP images of firmware v1.66, ADI `elfdump`.
Question: which `ASSUMED` forms do the images reach, and does `crates/nord-sharc` execute them like the simulators?

## Reach

`census_freq.py IMAGE_DIR --assumed` over the same 65,343 tiled instructions (8,970 distinct, six core sections of FX, PNO and ORG) as the census. A linear sweep also decodes data, so a count is an upper bound.

| Form (source) | Occurrences |
|---|---|
| long-word access (`moves.rs`) | 745 |
| `MODIFY` into another index (`dag_modes.rs`) | 493 |
| `RECIPS`, `RSQRTS`, `MANT`, `LOGB` (`float_misc.rs`) | 195 |
| `FPACK`, `FUNPACK` (`shifter_bits.rs`) | 179 |
| dual add/subtract (`multifunction.rs`) | 156 |
| timer registers and `EMUCLK` (`timer.rs`) | 72 |
| arithmetic `DO ... UNTIL` (`arith_jump.rs`) | 63, all data decoded as instructions ([sharc-loops](sharc-loops.md)) |
| `MODE2` access | 24 |
| `FADDR`/`DADDR` | 15, writes only |
| `LADDR` | 0 |
| loop and PC stack operations | 3, one immediate `PCSTK` write at three sites |
| bit FIFO, integer rounding multiply, plain `MR` clear, `SCALB`, `RFRAME`/`CJUMP` | 0 |

`PX`: the images only load `PX1` with an immediate.

## Edge cases on the simulator

`assumed_probe.py` pokes assembled instructions into the census probe with chosen values. The 21571 census itself (random states, [sharc-plus-census](sharc-plus-census.md)) covers the reached data forms.

| Group | Cases | Result |
|---|---|---|
| `dualfix`, `dualfloat` | 480 | equal |
| `scalb` | 320 | equal |
| `floatmisc` | 160 | one difference, **fixed**: `RECIPS` of a finite input above `2^126` sets STKY `AUS` (21489 and 21571) |
| `fpack` | 234 | **fixed**: ties round up, also on even values and in the denormal range (21489 and 21571); the model rounded ties to even |
| `funpack` | 13 | equal |
| `modify` | 120 | equal: the `B + L` equality cases and `Id != Is` immediate |
| `mulint`, `mrclear` | 28 | equal |
| `invalid40` | 8 | the 40-bit invalid result is `0x7FFFFFFFFF` as modelled; the model's `PX = Fn` keeps 32 bits (`PX1`), the simulator splits 40 bits over `PX2:PX1` (unreached) |
| `bitfifo` | 29 | 22 differ (unreached): see below |
| `lw`, `rframe`, `cjump`, `laddr` | see below | |

`lw` (30, including odd and high registers), `rframe`, `cjump` (absolute target): equal. `laddr`: the address is equal, the type bits differ (below).

Bit FIFO, undefined cases: the simulator wraps `BFFWRP` modulo 128 (`BITEXT` of 1, 31, 32, 33 bits from an empty FIFO leaves `0x7F`, `0x61`, `0x60`, `0x5F`), advances it by a deposit of 33, and sets `SF`. The model sets `SV` and leaves the pointer. The FIFO contents also survive `BFFWRP = 0`.

## Arithmetic loops

`gen_loops_probe.py <dir> <loops|entry|branch|trace|exit> --plus` builds for the 21571; `loops_measured.rs` replays each dump on the model.

| Probe | Cases | 21489 against model | 21571 against model |
|---|---|---|---|
| `loops` (no jump) | 1,071 | equal | 18 differ, all with the flag set by the last instruction |
| `entry` | 84 | equal | 4 differ |
| `branch` | 440 | equal | 306 differ |
| `trace` | 60 | equal | 35 differ |
| `exit` (new: the jump at `n - 2` decides the exit) | 160 | equal: the last instruction runs | 78 differ |

On the 21571 a jump to the next instruction at body index `n - 3` or `n - 2` of a body of 4 or more adds one pass, and earlier positions add none; the 21489 rules for the first position do not apply. Bodies of 2 and 3 instructions depend on the condition. No SHARC+ rule is modelled: the images have no such loop on a SHARC+ core (OQ37). The differences are pinned by `sharc_plus_*_probe_differs_where_pinned`.

`gen_stack_probe.py <dir> --plus` on the 21571 (`LADDR`, loop stack): the `LCE` code `0x0F` is equal; the type bits 31..29 are 2, 3, 4, 5, 5 for bodies of 1 to 5 instructions (21489: 2, 4, 6, 7, 7), and longer bodies read 7. `PUSH LOOP` exposes the previous entry instead of 0. Not modelled: the images never name `LADDR`.

## Timer, interrupts and the cycle clock (A15)

- The timer is on the path: FX unmasks `TMZHI` (`bit set imask 0x800`) and all cores set `MODE2.TIMEN`.
- `gen_core_probe.py <dir> --plus`: every `TCOUNT` read on the 21571 is 5 below the 21489 (`995 - k` against `1000 - k`), with the same slope and stop rule; the 19 `ASTAT`/`AF` words are equal. The model counts one cycle per instruction and reads 5 high (`the_sharc_plus_timer_reads_five_below_the_model`). Cycle costs are measured separately ([sharc-cycle-costs](sharc-cycle-costs.md), [sharc-stall-probes](sharc-stall-probes.md)).
- Status push on entry (`irq_status_probe.py`, `STKYx` bit 24): `TMZHI`, `TMZLI`, `SFT0I` and `SFT3I` push the status stack; the model pushed only for the two timer vectors. **Fixed** (`vectors.rs`, `SFT1I`/`SFT2I` inferred with them). `PARI`, `ILOPI`, `CB7I`, `SOVFI`, `BKPI`, `SECI`, `CB15I`, `FIXI`, `SFT1I` and `SFT2I` do not latch from `bit set irptl` there (the entry lands on another vector), so they are not measured. `SECI` is reached on FX: `seci_push_probe.py` raises SEC source 69 on the ADSP-21573 functional simulator and `SECI` pushes like the `SFT0I` control (`STKYx` changes one instruction after the entry; EMPIRICAL, sibling chip). **Fixed** too.

## Reproduce

```
python gen_census_probe.py OUT --plus && cc21k -proc ADSP-21571 -si-revision any -g -O0 -o OUT/cens21.dxe OUT/cens.asm OUT/cens.c
python assumed_probe.py OUT/cens21.dxe census21_fixture.txt --work W --easm <easm21k> --elfdump <elfdump> --census-run <sharc_census_run>
python seci_push_probe.py --work W
python irq_status_probe.py OUT/cens21.dxe --work W --easm <easm21k> --elfdump <elfdump>
python gen_loops_probe.py D exit --plus        # then cc21k, sim_run.py --target 21571 --exit _probe_exit
```

## Implications

- Three model changes: `FPACK` rounding, `RECIPS` `AUS` and the SHARC+ status push of the software interrupts and `SECI`.
- The rest of the reached data forms is VERIFIED; the `SECI` push is EMPIRICAL.

## Follow-ups

- OQ37: SHARC+ arithmetic loops, `LADDR` type bits, bit FIFO undefined cases, `PX` 40-bit transfers, the timer's 5 cycles.
