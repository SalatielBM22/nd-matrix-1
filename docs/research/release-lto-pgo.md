# LTO and PGO for release builds (issues #691, #654)

- **Checked:** 2026-12-22. LTO matrix on `main` @ `8d0ed3bc7`; PGO result on `main` @ `5246be0a6`. 4 vCPU x86_64 Linux VM (Intel Xeon), rustc 1.97.0.
- **Sources:** `ns4 bench` (9 scenarios, `--gui --layers 3` and `7`), `render_hash`, `valgrind --tool=callgrind`, `nm`, `llvm-profdata show`, `tools/pgo_release.py`.
- **Question:** Do LTO, `codegen-units = 1` or PGO make the release build render heavy presets faster without changing the sound?

## Answer

| Option | Instructions per block (geomean) | Wall clock | Sound | Adopted |
|---|---|---|---|---|
| `lto = "thin"` | 1.000 | no consistent gain | identical | no |
| `lto = "fat"` | 1.001 | no consistent gain | identical | no |
| `codegen-units = 1` | 1.009 | no consistent gain | identical | no |
| thin + 1 unit | 1.002 | no consistent gain | identical | no |
| fat + 1 unit | 0.989 | no consistent gain | identical | no |
| PGO | 0.91 (current `main`) | mean 4 to 6 % lower, p99 7 to 9 % lower | identical | **yes** |

"Identical" means: the same `ns4 bench` output hash in all 11 workloads and the same `render_hash` SHA-256 (`3e2d1bba...`) as the baseline build.

## LTO and codegen units (`8d0ed3bc7`)

Clean build of `ns4`, then `render_hash` on top:

| Build | `ns4` s | `render_hash` s | `ns4` bytes |
|---|---|---|---|
| baseline | 46 | 17 | 5,318,616 |
| thin | 45 | 19 | 5,215,896 |
| fat | 72 | 37 | 4,814,736 |
| `codegen-units = 1` | 79 | 19 | 4,934,240 |
| thin + 1 | 86 | 41 | 4,848,008 |
| fat + 1 | 101 | 43 | 4,690,312 |

- Instruction counts (callgrind, blocks 50 to 150 differenced): per scenario the variants lie within -3.1 % and +3.3 % of the baseline.
- Wall clock (5 interleaved runs of 1000 blocks): geomean of the median mean 0.98 to 1.01, of the median p99 1.02 to 1.05. One binary varies by up to 1.6x between runs on this VM, so only differences that repeat count.
- **The plugin gets no LTO from `[profile.release]`.** `nord-plugin` has `crate-type = ["cdylib", "lib"]`, and cargo passes no `-C lto` to it (`cargo build -v`). The `lib` type is needed by the standalone binary and the integration tests.

## PGO

Result on `5246be0a6`, training as in `tools/pgo_release.py`. "ns4" is the CLI's dependency graph, "app" is `ns4` built with `-p nord-gui`, whose `nord-core` is the one the GUI and plugin link. Median of 7 interleaved runs of 1000 blocks; ms per 128-frame block; instructions are callgrind.

| Scenario | instr. ns4 | instr. app | ns4 mean | ns4 p99 | app mean | app p99 |
|---|---|---|---|---|---|---|
| worst | -10.0 % | -10.1 % | 3.545 to 3.585 | 5.338 to 4.792 | 3.431 to 2.955 | 5.536 to 4.631 |
| typical | -10.3 % | -10.4 % | 1.097 to 1.014 | 1.774 to 1.620 | 1.194 to 1.086 | 1.820 to 1.682 |
| idle | +3.4 % | +3.2 % | 0.810 to 0.942 | 1.347 to 1.392 | 0.869 to 0.812 | 1.385 to 1.291 |
| release | -8.1 % | -8.2 % | 1.952 to 1.781 | 3.046 to 2.771 | 1.888 to 1.974 | 2.922 to 3.094 |
| worst-fw-chorus | -9.5 % | -9.6 % | 3.570 to 3.694 | 5.814 to 5.177 | 3.729 to 3.370 | 6.539 to 5.151 |
| worst-fw-spin | -8.6 % | -8.9 % | 4.355 to 3.739 | 6.312 to 6.033 | 3.821 to 3.769 | 5.962 to 5.290 |
| organ-bass | -10.4 % | -10.5 % | 1.133 to 1.008 | 1.926 to 1.572 | 1.242 to 1.200 | 2.034 to 1.807 |
| organ-bass-fast | -10.4 % | -10.5 % | 1.263 to 1.081 | 2.074 to 1.735 | 1.188 to 1.141 | 1.866 to 1.796 |
| organ-farfisa | -8.5 % | -8.6 % | 1.121 to 1.230 | 1.787 to 1.940 | 1.190 to 1.116 | 1.896 to 1.852 |
| gui 7 layers | -13.2 % | -13.2 % | 2.892 to 2.647 | 4.683 to 4.566 | 3.528 to 3.135 | 4.742 to 4.334 |
| gui 3 layers | -12.1 % | -12.2 % | 1.528 to 1.482 | 2.635 to 2.608 | 1.595 to 1.469 | 2.607 to 2.258 |
| geomean | -9.0 % | -9.1 % | -3.8 % | -6.6 % | -6.4 % | -9.0 % |

- The measured workloads are also training workloads, so these numbers are the favourable case. With the `bench` scenarios left out of the training (on `8d0ed3bc7`) the geomean was still -10 % instructions, but `worst-fw-spin` was +7.7 %: code that the training never runs is optimized as cold.
- Adding fat LTO and one codegen unit to PGO (on `8d0ed3bc7`) gave 2 to 3 % fewer instructions. Its wall-clock geomean over 5 runs was better (0.91 against 0.95 of the baseline), but 21 paired runs of `worst` and `worst-fw-chorus` showed no gain over PGO alone. It costs 330 s against 190 s for the two binaries including training. Not adopted.
- Full release set on Linux (`ns4`, GUI, standalone, plugin bundles): 349 to 411 s without PGO; training 139 s plus 451 s with it.
- Size: `ns4` +8 %, GUI +1 %, standalone +1 %, plugin +1 % (on `8d0ed3bc7`, three training graphs).

## One training build is not enough

Profiles are matched by symbol name, which contains a hash of each crate's resolved features. `nord-core` built with `-p nord-core` and built with `-p nord-gui` or `-p nord-plugin` get different hashes. A profile from the first build matched no `nord-core` function of the GUI, standalone or plugin, with no warning. `tools/pgo_release.py` therefore trains once per release build selection (`GRAPHS`), and a test compares that list with the `-p` packages of `release.yml`. After the change `nm` shows each shipped binary's `nord-core` hash in the merged profile.

## How released binaries get their profile

Each `release.yml` build job (Linux x86_64, Windows x86_64 MSVC, macOS arm64) installs the `llvm-tools` component and runs `python tools/pgo_release.py --target <triple>` before the build steps. The script builds instrumented `ns4` and `render_hash` in `target/pgo/build`, runs them on synthetic engines only (no firmware, no `.ns4b`: D20, D128), merges the counters and sets `CARGO_ENCODED_RUSTFLAGS=-Cprofile-use=...` for the later steps. The GUI, standalone, CLAP and VST3 are not run: they reuse the `nord-core` counters. Nothing is committed or uploaded.

## Implications

- Heavy presets render with about 9 % fewer instructions. This does not meet the PRD budget (0.8 ms) and does not by itself put `worst` under the 2.667 ms deadline on this VM.
- Code outside the training (LLE engine, firmware-file paths, user samples) has zero counts and may be optimized as cold.

## Follow-ups

- Release dry run 50997410375 passed: training and builds succeed on Linux (9 min job), Windows (16 min) and macOS (16 min). That the profile matches symbols in the shipped binaries is checked with `nm` on Linux only.
- Measure the LLE engine with and without PGO on a machine that has the firmware files.
- Instruction count of `idle` rose 3 % with PGO; not investigated.
