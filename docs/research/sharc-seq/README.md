# SHARC sequencer probes (ADSP-21489 simulator)

`gen_loops_probe.py` (arithmetic loops), `dxe2fixture.py` (cuts a probe out of a .dxe), `*_fixture.txt` (machine code), `*_measured.txt` (simulator output), `*_cases.txt` (case list). Procedure and results: `../sharc-loops.md`; checks: `crates/nord-sharc/src/core/loops_measured.rs`, harness `probe_fixture.rs`.

## Headless runs (no GUI)

`sim_run.py` runs a probe `.dxe` on the CCES ADSP-21489 simulator through CCES's own `TpsdkServer` API and writes the
output array in the `*_measured.txt` format (about 0.1 s per run, byte-identical to a Memory Browser dump: checked on
the stack probe, 336 words).

```bash
python sim_run.py path/to/probe.dxe --count 336 --output probe_measured.txt
```

It needs CCES 2.12.1 with an active licence (never touched) and re-runs itself under a 32-bit Python 3.6 because
`TpsdkServer` is a 32-bit 3.6 SWIG module: set `NS4_SIM_PYTHON`, or `pyenv install 3.6.8-win32` (pyenv-win), or have
`py -3.6-32`. `--out`/`--exit` take a symbol or address (defaults `_out`, `___lib_prog_term`). Build the `.dxe` as in
`../sharc-loops.md`: `cc21k -proc ADSP-21489 -si-revision any -g -O0 -o x.dxe x.asm x.c`.

Loop cycle cost, nested loops and conditions: `gen_loopcost_probe.py <dir> loops|nest|cond|lcenot|sfnot [--plus] [--only S --tag T]`, `loopcost_*` (21489) and `loopcost21_*` (21571) fixtures, measured dumps and `loopcost_*_names.json`; findings `../sharc-loops.md`, check `crates/nord-sharc/src/core/loopcost_measured.rs`. On the 21571 `Run(wait)` has no timeout: kill a hanging probe from outside.

Loop variants: `gen_loops_probe.py <dir> loops|entry|branch|simd` (`branch_*`, `simd_loops_*`; findings `../sharc-loops.md`).

Stack probe: `gen_stack_probe.py`, `stack_fixture.txt`, `stack_measured.txt`, `stack_names.json`; findings `../sharc-stacks.md`, check `stack_measured.rs`.

SIMD: `gen_simd_probe.py`, `simd_fixture.txt`, `simd_measured.txt`, `simd_names.json`; results in `../sharc-simd.md`, check in `crates/nord-sharc/src/core/simd_measured.rs`.

Census diff (every firmware instruction against the simulator): `gen_census_probe.py`, `sim_batch.py`, `census_diff.py`, `census_regress.py`, fixtures `census_*.txt`; results `../sharc-census-diff.md`, check `crates/nord-sharc/src/core/census_regress.rs`.

Cycle costs and stall categories: `gen_cycle_probe.py [--plus]`, `cycle_*` (21489) and `cycle21_*` (21571) fixtures, measured files and names; results `../sharc-stall-probes.md`, check `crates/nord-sharc/src/core/cycle_measured.rs`. Build: `python gen_cycle_probe.py OUT [--plus] && cc21k -proc ADSP-21489|ADSP-21571 -si-revision any -g -O0 -o OUT/cycle.dxe OUT/cycle.asm OUT/cycle.c`; run: `sim_run.py OUT/cycle.dxe --count 107 --exit _probe_exit` (21571: load once, `Run(wait)` to `_probe_exit`, read `_out` as memory type 5; stall causes: `EnablePipeline` at the probe entry, `StepAsm(0, 1)`, `GetPipelineSamples`).
Core probe (ASTAT.AF, core timer latency): `gen_core_probe.py`, `core_fixture.txt`, `core_measured.txt`, `core_names.json`; results `../sharc-core-probes.md`, check `crates/nord-sharc/src/core/core_measured.rs`.
ADSP-21573 peripheral probes P1 to P8 (SEC, MDMA, 2D, TRU, L2, SPI2 stub window, reset values): `python periph_probe.py [--save]` (builds `gen_periph_probe.py`, runs `sim_run.py --target 21573`), `periph_measured.txt`, `periph_names.json`; results `../sharc-periph-probes-21573.md`, check `tools/tests/test_periph_probe.py`.
Core facts (SRCU swap, PC stack overflow, FADDR/DADDR, SIMD STKYy): `gen_corefacts_probe.py <dir> facts|ovf|ovf2|ovf3|ovf4|ovf5|ovf6 [--plus]` (`ovf3..6`: SOVFI latch, handler and RTS after a PC stack overflow; `ovf5` needs the C file the generator writes), `corefacts_fixture.txt`, `corefacts_measured.txt` (21489), `corefacts21_measured.txt` and `corefacts_ovf*_measured.txt` (21571), `corefacts*_names.json`; results `../sharc-core-facts-probes.md`, check `crates/nord-sharc/src/core/corefacts_measured.rs`. On the 21489 build pass `--out 0xB2000` to `sim_run.py` (two `_out` symbols).
Interrupt entry: `gen_irq_entry_probe.py [A3 B12 ...]`, `irqentry_fixture.txt` (built with `dxe2fixture.py --nw --nwcopy`), `irqentry_measured.txt`, `irqentry_names.json`; findings `../sharc-irq-entry.md`, check `crates/nord-sharc/src/core/irq_entry_measured.rs`. The vector table of the C runtime is at normal-word `0x8C000` (vector n at `+4n`).

libdsp cycle counts (bean `ns4-vhdf`): `libdsp_cycles/` holds our probe sources (`t_simd.c`, `t_nosimd.c`, `main.c`, `t_entry.s`); the fixture holds ADI library code and stays in `.reference/libdsp_cycles_fixture.txt`; findings `../cces-cycle-model-check.md`, check `crates/nord-sharc/src/core/libdsp_cycles_measured.rs`.

Context probe (bean `ns4-f8ya`): `gen_ctx_probe.py <dir> --groups=ent,br,blk,nest` (loop-entry context, in-loop branches and flag stall, dual-read block size, loop nests; 21489), dumps `ctx_*`, checks `crates/nord-sharc/src/core/ctx_costs_measured.rs`; results `../sharc-cycle-costs.md`.

Steady-state cost per loop iteration (bean `ns4-f8ya`): `gen_cost_probe.py <dir> [--plus] [--skip-hangs] [--range=LO:HI]` (33 loop bodies in `lcntr` loops of N = 8 and 40, cold and warm; `--skip-hangs` for the 21489, whose simulator never returns for six shapes), `cost_steady_table.py names.json measured.txt` (cycles per iteration), `cost_steady_{measured.txt,names.json,fixture.txt}` (21489) and `cost_steady21_*` (21571); results `../sharc-cycle-costs.md`, checks `crates/nord-sharc/src/core/cost_steady_measured.rs` and `cycle_costs.rs`. Build: `python gen_cost_probe.py OUT [--plus --skip-hangs] && cc21k -proc ADSP-21489|ADSP-21571 -si-revision any -g -O0 -o OUT/cost.dxe OUT/cost.asm OUT/cost.c`; run `sim_run.py OUT/cost.dxe --count 117 --exit _probe_exit` (21571: `--target 21571 --count 141`, one 140 s start-up).
