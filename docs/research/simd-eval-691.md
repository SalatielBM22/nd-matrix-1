# Block processing and runtime SIMD: a measured prototype (issue #691)

- **Checked:** 2026-12-21, `main` @ `cac8472`, 4 vCPU Intel Xeon x86_64 container (AVX-512 capable), release build.
- **Sources:** `valgrind --tool=callgrind` on `ns4 bench --scenario idle|typical|worst --blocks 400`; a standalone crate holding a copy of `FwCabinet::process_block4` (400 taps, 4 frames, 2 channels, two chains), `fearless_simd` 1.4.0.
- **Question:** Would block processing plus runtime-dispatched SIMD, as #691 proposes, pay for itself without changing an output bit?

## 1. What block processing alone could remove

Self instructions of the per-frame engine code (`engine/mix.rs`, output routing, morph application) in `idle`: about 1.7 % of the program. `typical` and `worst` are similar or lower. The cost is inside the stateful per-sample kernels (reverb register machine, rate matcher, filters), which a block API does not shorten by itself. The reverb and the amp stage already group four frames internally.

## 2. Prototype on the cabinet FIR

The cabinet is the best candidate: a long FIR whose four frames and two channels are independent accumulators, so eight lanes keep every summation order. All variants compare bit for bit with the current loop at every split position (1..399).

| Variant | ns per 4 frames, two runs, best of 15 | Speed-up |
|---|---|---|
| current loop, SSE2 autovectorised | 399, 461 | 1.00x |
| same loop, `#[target_feature(enable = "avx2")]` | 301, 332 | 1.33x, 1.39x |
| explicit `f32x8` through `fearless_simd` dispatch | 263, 296 | 1.51x, 1.56x |

The third row differs from the second in the data layout too (both channels in one register), so it does not show that the library itself is faster than raw intrinsics. No FMA was used in any variant; contraction would change bits.

The explicit kernel loads one tap's history as `f32x4(left).combine(f32x4(right))` and adds `x * tap` into two `f32x8` accumulators (the two chains), falling back to scalar lanes for the four taps around the chain split.

## 3. What it would be worth

The cabinet rows are about 6 % of `idle` instructions and do not appear in the default `typical` program. At 1.4x to 1.6x that is about 2 % of `idle`, less of `worst`, nothing for `typical`. This is derived from the two measurements above, not measured end to end. Not measured: NEON, and Windows.

## Implications

[D501](../decisions/D501-no-simd-library-and-no-engine-block-processing-yet-a.md) (proposed): no SIMD dependency and no block API yet.

## Follow-ups

- Block processing across racks, one SIMD lane per rack, for the rate matcher and the biquads: keeps each order, unlike vectorising inside one sum. Needs the engine to hand every rack a block first.
- Two-lane `E40` arithmetic for the reverb (`PEx` / `PEy` run the same operation). The zero, tie and exponent-distance branches need a mask form; not prototyped.
- Revisit the cabinet if the reverb stops dominating.
