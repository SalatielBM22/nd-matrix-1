### D476. The wavetable bank is built from shared sine rows

- **Status:** proposed 2026-12-22 (renumber on merge). Output bit-identical.
- **Decided by:** performance task (#691, #654).
- **Context:** The first `Stage4Engine::new` of a process took about 88 ms in a release build on a 4-core Xeon, and about 77% of its instructions were the `synth_wavetable.rs` bank (64 tables, 8 mip levels, 256 samples): `wavetable_harmonic_amp` (`powf`, `sin`) and one `sin` per harmonic were evaluated again for every sample of every mip level.
- **Decision:** Evaluate each harmonic's amplitude once per table, the Lanczos factor once per harmonic of a mip level, and each sine row `sin(TAU k s / 256 + skew)` once per `(skew, k)` across the whole bank. Harmonics are still added in ascending order to every sample. The temporary rows (under 1.2 MiB) are freed after the build.
- **Why:** The same floating-point operations in the same order, so the bank is bit-identical (`bank_is_bit_identical_to_the_per_sample_formula`). First construction: 87.5 ms to 20 ms; callgrind 1,025 M to 259 M instructions.
- **Alternatives:** Generate the bank at build time or commit it (rejected: `libm` differs between platforms, so the output would no longer match the runtime build); a sine recurrence or indexing `k * s mod 256` (rejected: changes bits); build tables lazily on first use (rejected: initialisation on the audio path).
- **Impact:** `synth_wavetable.rs`, [synth-engine](../specs/synth-engine.md). Allocation count of the first construction rises by about 800 (the rows); later constructions are unaffected.
