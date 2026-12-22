# Release tails run 20 times slower in the subnormal range (issue #691)

- **Checked:** 2026-12-21 (`main` @ `69b7e70`, 4 vCPU x86_64 Linux container, release build)
- **Sources:** a timing probe around `Scenario::Worst` with the keys released after 2 s under three MXCSR modes, `ns4 bench --scenario release`, `crates/nord-core/src/{bench_release,flush_denormals}.rs`, nih-plug `src/wrapper/util.rs` (`process_wrapper`).
- **Question:** Issue #691 reports 280 % load and every block late in the standalone, also with no key held. What do held-key benchmarks miss?

## Measurement

Worst case (7 layers, 88 keys, every FX rack, master compressor), mean ms per 128-frame block, one second averaged:

| Seconds after start (release at 2 s) | 1 | 3 | 10 | 20 | 39 |
|---|---|---|---|---|---|
| default float mode | 2.61 | 15.95 | 17.91 | 16.17 | 15.98 |
| flush-to-zero | 2.36 | 0.75 | 0.65 | 0.76 | 0.79 |
| flush-to-zero and denormals-are-zero | 1.90 | 0.73 | 0.68 | 0.72 | 1.01 |

The block deadline is 2.667 ms. The cost does not recover in the 60 s measured: recursive states keep decaying inside the subnormal range.

`ns4 bench --scenario release --blocks 1500` (timing starts 2 s after the release): 16.86 ms mean, 25.19 ms max without the guard; 0.83 ms mean with it; hash `0xbecc4fd90a6172f5` both times.

## Who was exposed

| Caller | Flush-to-zero before D441 |
|---|---|
| plugin `process()` | yes, nih-plug `process_wrapper` |
| standalone CPAL callback | no |
| `ns4 bench`, `ns4 bench --gui` | no |

The earlier "no denormal cost" result (`docs/specs/gui-audio.md`, `idle-cpu-691.md`) used held chords, key churn and an engine that had never sounded. None of these decays into the subnormal range.

## Output

Flushing only changes values below 1.2e-38 (about -758 dBFS). The hashes of the `worst` (40 s including the tail), `typical`, `idle`, `release` and `--gui` benches are equal with and without it. The stereo hash of a 40 s `typical` render with its tail differs: the output itself becomes subnormal there and is now zero.

## Implications

- The standalone holds `FlushDenormals` in its callback (D441). Any new real-time caller of the engine must hold it too.
- Offline renders (`ns4 render-patch`, `program_sweep`, golden tests) keep the default mode, so no golden hash moves.
- This does not explain reports against the plugin, which already flushed. See the reset and editor work tracked under #691.

## Follow-ups

- Measure on aarch64 (the guard sets FPCR.FZ; subnormals are expected to be cheaper there).
- Ask the #691 reporter to re-run the standalone with a build that has D441.
