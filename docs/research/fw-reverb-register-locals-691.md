# Firmware reverb: registers in locals (issue #691)

- **Checked:** 2026-12-22, `main` @ `4b834b75`, 4 vCPU Intel Xeon x86_64 container, release build.
- **Sources:** `fx_reverb_speed -- --blocks 400 --repeat 9` (sum of the ms per 480 frame block over the 11 covered `kRvbType` values), interleaved runs; `ns4 bench`; `tools/fx_rvbmulti_rust_gen.py`.
- **Question:** With the firmware reverb the default, seven racks each run one. What in the generated multi-tap steps is not reverb arithmetic?

The 441 generated steps kept the 16 data registers in the `Core` struct. The compiler cannot prove that a store to the delay line leaves them alone, so it reloaded them after every store and could not carry a value from one step to the next in a CPU register.

The generator now keeps them in a local array and writes it back at the end and around the call of the core. No operation reads the struct's registers (each takes its operands as values), so the output is the same bit for bit.

| Build | sum, ms per 480 frames, 5 interleaved runs |
|---|---|
| `main` | 6.3 to 6.7 |
| registers in locals | 5.7 to 6.2 |
| #1048 (inlining and page lookup) alone | 5.7 to 6.3 |
| both | 4.7 to 5.2 |

The two changes help each other: together they are about 1.3x. The per-type output hashes of `fx_reverb_speed` and the five `ns4 bench` hashes equal those of `main`.

## Tried and not adopted

- The same for the address registers (`I`, `M`, `L`, `B`): no gain over the data registers alone (4.99 to 5.56 against 4.94 to 5.21).
- Force-inlining every op on top of the locals: 5.6 to 5.9, slower than both changes without it.

## Implications

The reverb is still the largest single cost of a factory program with seven firmware reverbs. The remaining work per step is the 40-bit arithmetic on two lanes and the delay line accesses.

## Follow-ups

- Racks with identical reverb settings run identical control flow and addresses on different data; running them as SIMD lanes needs the engine to hand every rack a block first.
- The Spring reverb (`fw_rvb_steps.rs`) has its own generator and is unchanged.
