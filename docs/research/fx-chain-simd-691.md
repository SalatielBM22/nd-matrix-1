# SIMD across the effect chains, and a flat reverb wrapper (issue #691)

- **Checked:** 2026-12-22, `main` @ `6b77d355`, 4 vCPU Intel Xeon x86_64 KVM guest (AVX-512 capable), release build.
- **Sources:** `valgrind --tool=callgrind` on `ns4 bench --scenario idle|typical|worst --blocks 400`; `ns4 bench` and `ns4 bench --gui`; `fx_reverb_speed`; a throwaway test (not committed) that compiled the generated reverb steps against a register machine with one lane per rack; `crates/nord-core/src/fx/{fw_rvbm_flat,fw_ext40}.rs`.
- **Question:** With the block render (D1097), is it worth computing several racks in one SIMD instruction?

## 1. What can share instructions across racks

| Work | Share of instructions, typical / worst | Across racks |
|---|---|---|
| Firmware multi-tap reverb | 43 % / 31 % | Racks of the same type run the same instructions and addresses on different data. Colour and amount only change data. Different types do not batch, and the bank toggle of the racks must be in phase |
| Amp stage and cabinet | 0 % / about 10 % | Straight line. The cabinet already uses 8 lanes inside one rack (D1102) |
| Tone stack, rate matcher | a few percent | Straight line, small |
| Synth, piano, organ | the rest | Generators, not effect chains |

## 2. Prototype: one lane per rack for the whole reverb

The generated wrapper and core, unchanged, ran on a machine whose registers and data words hold one value per rack. Output equal bit for bit to seven separate reverbs (type 9).

| Racks | time per rack against one reverb at a time (portable build) | same, `target-cpu=x86-64-v3` |
|---|---|---|
| 2 | 1.04x faster | 1.4x at best, noisy |
| 4 | 1.32x | 1.0x to 1.7x |
| 7 | 1.33x | 1.3x to 2.0x |

At 1.33x on 31 % of `worst` this is about 8 % of the block at most (derived), with every rack of one type. It also needs the FX jobs split at the reverb, a phase check, and workers that take groups of racks. **Under the 10 % stop rule: not built.**

## 3. What did pay: the wrapper without the register machine

The wrapper (three biquads, the core call, three biquads, the mix) has no branch and no address that depends on the signal, and was about half of a reverb call. `fw_rvbm_flat.rs` is the same arithmetic on plain arrays, both channels together, with two-lane `E40` operations (`Fp::add2`, `sub2`, `mul2`: one exponent test or tie test for the pair, rounding without branches). No intrinsics, no `unsafe`, no CPU detection; the same code on x86-64 and aarch64.

| Measure | before | after |
|---|---|---|
| `fx_reverb_speed`, types 2..11, min of 10 interleaved runs | 5.18 ms | 3.51 ms (1.47x) |
| instructions, `idle` | 3.447 G | 3.368 G (-2.3 %) |
| instructions, `typical` | 6.522 G | 5.669 G (-13.1 %) |
| instructions, `worst` | 18.888 G | 17.050 G (-9.7 %) |

Wall time, ms per block, medians of 21 alternated runs (`--blocks 1000`, `worst` 600):

| Scenario | mean | p99 |
|---|---|---|
| `typical`, one core | 1.085 to 0.905 (-17 %) | 1.815 to 1.590 (-12 %) |
| `typical`, 3 FX workers | 0.953 to 0.866 (-9 %) | 1.338 to 1.250 (-7 %) |
| `worst`, 3 FX workers | 2.597 to 2.461 (-5 %) | 3.776 to 3.437 (-9 %) |

This VM is noisy: an earlier 7 round run had `typical` with workers 17 % slower, and `ns4 bench --gui` (7 rounds) had the mean unchanged and p99 18 % lower. The instruction counts are the firmer evidence.

Equal output: the hashes of all nine `ns4 bench` scenarios (with and without workers), of `ns4 bench --gui`, and the SHA-256 of `render_hash`.

### Measured again on top of parallel layer generation (#1201)

`main` after #1201 against the merge, medians of 15 alternated runs, `--blocks 600`, ms per block:

| Scenario | 0 workers, mean / p99 | 3 workers, mean / p99 | 3 workers `--paced`, mean / p99 |
|---|---|---|---|
| `typical` | -3 % / -10 % | -15 % / -19 % | -16 % / -21 % |
| `worst` | -4 % / -11 % (paired: -11 % / -12 %) | 1.744 to 1.463 (-16 %) / -16 % | -10 % / -16 % |

Instructions: `typical` -12.4 %, `worst` -9.4 %. Hashes of the nine scenarios and `render_hash` equal `main`.

Non finite input: infinities leave the same words as the generated wrapper. Where a value is NaN both are NaN, but the sign may differ: Rust does not fix it.

## Implications

The worst case gains about 9 % of its instructions. With the FX workers on top of #1201 it gains 10 to 16 % of its wall time on this host. SIMD across racks would add less than that on top.

## Follow-ups

- The reverb core is now about 70 % of a reverb call. A flat core is the same method on 240 steps with loops, packed 16 bit floats and circular addresses.
- Not measured: aarch64, Windows, macOS, a DAW.
