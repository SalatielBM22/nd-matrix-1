# `sharc-pass` run time

Checked: 2026-12-22. Sources: `perf record` of `sharc-pass` (release) on the PNO Core1 image of OS v1.66 (local, never committed) with the scripts of [pno-full-pass](pno-full-pass.md).

Question: can the long oracle passes be made fast enough for CI, with bit-identical results?

## Findings

| What | Result |
|---|---|
| Start-up of `sharc-pass` (boot to the poll loop) | 0.1 s |
| Where a pass spent its time before | about 92 % in `run_pass` bookkeeping: two `dm_read` loops over 720K words (snapshot and diff) on every pass |
| Change | without a peripheral model or read watch, `snapshot` / `diff` read the backing arrays (`runner/pass_mem.rs`); a direct-mapped filter keeps repeat PCs out of the `visited` set |
| 2 x 1,500 passes (Pipe and Vox chord), 3 runs each, 4 vCPU Linux container | 25.7 s before, 3.1 s after (8.3x) |
| Outputs (`--wav`, `--raw`, `--rec`, `--watch`, `--calls`, `--dump` and the report) | byte-identical before and after |
| The 140 s start-up in other notes | the C runtime of Analog Devices' ADSP-21571 cycle-accurate simulator (`docs/research/sharc-seq/sim_run.py`), not this repository's code |

## Implications

- Code here cannot shorten the 21571 census diff: its time is in the vendor simulator, which needs a licensed CCES install. CI already replays the recorded answers (`core/census_regress.rs`).
- `sharc-pass` needs the firmware image, which is never tracked (D20, D128), so a public CI job cannot run it.

## Follow-ups

- A pass still takes about 1 ms. `snapshot` and `diff` remain a large share; a caller that does not read `PassReport::changed` could skip them.
