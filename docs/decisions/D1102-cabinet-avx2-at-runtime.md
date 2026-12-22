### D1102. The cabinet block kernel also runs as an AVX2 build, chosen at runtime, without a SIMD library

- **Status:** accepted.
- **Decided by:** owner, 2026-12-22 (asked for SIMD after [simd-eval-691](../research/simd-eval-691.md), relayed by the coordinating session); the choice between a library and `target_feature` was made in this pull request.
- **Context:** Portable x86-64 builds are SSE2. D501 measured the cabinet FIR at 1.3x to 1.4x with AVX2 and 1.5x to 1.6x with explicit `fearless_simd` vectors, about 6 % of `idle`.
- **Decision:** Compile the same kernel source with `target_feature(enable = "avx2")` and pick it when the cabinet is built.
- **Why:** One source, so one summation order and nothing to keep in step; no new dependency or licence notice; Rust does not fuse multiply and add, so the bits are equal ([cabinet-avx2-691](../research/cabinet-avx2-691.md)).
- **Alternatives:** `fearless_simd` with an explicit 8 lane kernel (a little faster, a second copy of the chain split logic and a new dependency); `-C target-cpu=x86-64-v3` for the whole binary (not portable).
- **Impact:** `fx/{fw_cabinet,fw_cabinet_simd}.rs`. Supersedes the SIMD part of D501.
