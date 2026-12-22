# AVX2 cabinet kernel (issue #691)

- **Checked:** 2026-12-22, `main` @ `9dfdfbf0`, 4 vCPU Intel Xeon x86_64 container, release build.
- **Sources:** `ns4 bench`; `valgrind --tool=callgrind --blocks 400`; `crates/nord-core/src/fx/{fw_cabinet,fw_cabinet_simd}.rs`.
- **Question:** What does the AVX2 build of the cabinet block kernel give inside the engine?

| Scenario | instructions | mean ms per 128 frame block, two interleaved runs (median of 7) |
|---|---|---|
| idle | -5.5 % | 1.99 to 1.81, 2.38 to 2.21 |
| worst | -2.7 % | 3.82 to 3.19, 4.05 to 4.12 |
| typical | 0.0 % | unchanged (no amp cabinet) |

All nine `ns4 bench` hashes equal `main`. A unit test runs both builds side by side over 600 blocks per cabinet and compares bits.

## Implications

A small gain for programs with an amp cabinet only. Heavy presets dominated by reverbs do not move.

## Follow-ups

- NEON is the aarch64 baseline; the portable build already uses it.
- Valgrind has no AVX-512, so wider builds would need another way to count.
