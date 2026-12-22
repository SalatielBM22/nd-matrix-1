### D501. No SIMD library and no engine block processing yet; a measured cabinet prototype is bit identical at 1.3x to 1.6x

- **Status:** superseded (the block processing part, by D1097; the SIMD part is unchanged).
- **Decided by:** pending (owner).
- **Context:** Issue #691 proposes block processing and runtime-dispatched SIMD through `fearless_simd`. Portable release binaries are SSE2 on x86-64.
- **Decision:** Add neither for now. Keep removing repeated and bounds-checked work in the scalar paths.
- **Why:** [simd-eval-691](../research/simd-eval-691.md): the engine's per-frame bookkeeping is under 2 % of the instructions, so a block API alone has little to remove. The cabinet FIR runs 1.3x to 1.4x faster with AVX2 and 1.5x to 1.6x with explicit 8-lane `fearless_simd` vectors, bit identical, but it is only about 6 % of `idle`.
- **Alternatives:** `fearless_simd` on the cabinet now (safe API, Apache-2.0 OR MIT, one new dependency); `#[target_feature(enable = "avx2")]` with runtime detection (no dependency, needs `unsafe`); block processing across the seven racks so each rack is a SIMD lane (keeps each summation order; large refactor, not prototyped).
- **Impact:** none on code. [simd-eval-691](../research/simd-eval-691.md).
