# Rate matcher FIR over contiguous slices (issue #691)

- **Checked:** 2026-12-21, `main` @ `cac8472`, 4 vCPU Intel Xeon x86_64 container, release build.
- **Sources:** `valgrind --tool=callgrind` on `ns4 bench --scenario idle|typical|worst --blocks 400`; `crates/nord-core/src/fx/{fw_rate_match,rate_fir}.rs`.
- **Question:** `RateMatch::process_frame` is about 7 % of `typical`. It runs on every frame of the reverb and amp stages, sounding or not. What in it is not the filter itself?

Each tap interpolated its coefficient through two indexed table reads, masked the ring index and tested whether the tap lies before the first frame.

The two table rows and the ring are now slices: the skipped head is computed once and the ring is split at its wrap (`rate_fir.rs`). The loop has no bounds checks. Each channel still adds in tap order, so the sum is the same bit for bit; a test compares it with the indexed loop at every wrap position, with inputs spread over 50 binades.

| `--blocks 400` | instructions before | after |
|---|---|---|
| idle | 13.02 G | 12.13 G (-6.8 %) |
| typical | 12.04 G | 11.58 G (-3.9 %) |
| worst | 24.06 G | 23.17 G (-3.7 %) |

Hashes of `worst`, `typical`, `idle`, `organ-bass` and `organ-farfisa` equal a build of `main`.

## Implications

The remaining cost of the matcher is the ordered additions, a dependent float chain per channel. Wider SIMD cannot shorten it without changing the order, which changes the output.

## Follow-ups

- Running several racks' matchers side by side (one SIMD lane per rack) keeps each order; it needs block processing across racks.
