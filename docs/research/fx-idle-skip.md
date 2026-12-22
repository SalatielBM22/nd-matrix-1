# Skipping silent FX chains (issues #691, #654)

- **Checked:** 2026-12-22, `main` @ `02f3e6e0`, 4 vCPU x86_64 container, release build.
- **Sources:** `ns4 bench` (every scenario, 5 interleaved rounds against the base build, medians), `render_hash`, `valgrind --tool=callgrind ns4 bench --scenario idle`, temporary probes on `LayerFxChain` and `ReverbMulti`.
- **Question:** Which FX chains can the engine skip without changing any output bit, now or later?

## Fed chains never become silent

A worst-case chain (all stages on) was fed 0.5 s of sine, then zeros. The output fell to about `2.9e-36` after 50 s and stayed there until the end of the run (180 s), with flush-to-zero on. Removing any one stage (Mod 1, Mod 2, amp, EQ, compressor, delay, reverb), or delay and reverb together, leaves a residue of the same order (`1e-36` to `3e-36`, checked for 80 s). The residue is part of the output, so **a chain that was fed once cannot be skipped bit exactly**. Which stage holds it was not isolated.

So the pressed-key scenarios and `release` gain nothing.

## Never-fed chains

Their output is exactly `+0.0`. Their state still moves (LFO phases, ring indices, rate converters), so the chain cannot simply be frozen. One such worst-case chain costs 1.61 us per frame, 0.47 us of it without the reverb: the multi-tap reverb and its rate converter are about 70 %.

While its delay line has never held a sample, a call of the multi-tap routine changes only:

| State (row offset from `c[-32]`) | Per two calls |
|---|---|
| DM ring pointers 10, 11 | back 4, modulo the ring length |
| SDRAM line pointers 19, 20 | back 2, modulo the line length |
| LFO phase pairs (82, 83) and (98, 99), steps `d` in 81 and 97 | `p1 += 2 p0`, then `p0 += 2 d`, modulo 2^32 |
| Delayed copies, tap offsets, registers | functions of the above |

So `n` silent calls have a closed form. The skip counts them, applies the jump and runs the last 4 or 5 calls for real (at most 5 calls, whatever the length of the sleep). It starts once both smoother words (offsets 3 and 4) have rested for 8 calls; an amount or colour change restarts that wait.

Tests (`fx/fw_rvbm_idle.rs`) compare memory, registers and output bits with a machine that ran every call: all ten types and three colours, every wake distance from 0 to 39 calls, and 100,003 calls. A one-off run with 3,000,001 calls also passed.

## Result

Bit identical: all nine `ns4 bench` hashes and the `render_hash` file equal the base.

| Scenario (128 frames at 48 kHz) | mean ms, base to new | p99 ms, base to new |
|---|---:|---:|
| `idle` | 1.76 to 0.87 | 2.62 to 1.55 |
| `typical` | 1.64 to 1.13 | 2.52 to 1.82 |
| `organ-bass` | 1.42 to 1.08 | 2.39 to 1.80 |
| `organ-bass-fast` | 1.44 to 1.06 | 2.41 to 1.81 |
| `organ-farfisa` | 1.50 to 1.08 | 2.52 to 1.76 |
| `worst` | 3.07 to 3.25 | 5.00 to 5.08 |
| `release` | 1.60 to 1.75 | 2.56 to 2.95 |
| `worst-fw-chorus` | 3.38 to 3.41 | 5.45 to 5.74 |
| `worst-fw-spin` | 3.89 to 3.91 | 6.26 to 6.37 |

The last four rows run no new work beyond one flag test per reverb call; the differences are host noise (single rounds spread more than that).

## Amp stage at rest

The firmware amp stage is skipped by a fixed point test instead of a closed form (`fx/fw_amp_idle.rs`): on a `+0.0` block with an all zero cabinet history, a drive context that a block leaves unchanged will never change. The drive rests from its second silent block. Valgrind instruction counts over 200 blocks from a cold start, against `main` with the reverb skip:

| Scenario | Instructions |
|---|---:|
| `idle` | -15 % |
| `typical` | +1 % |
| `organ-bass-fast` | +0.3 % |
| `worst` | +0.3 % |

Only never-fed chains with the amp on gain. All nine `ns4 bench` hashes and the `render_hash` file equal `main`. Wall-clock timing on this host was too noisy to resolve the change (medians of the same base binary moved by more than the difference).

## Silent rate matcher rings

`RateMatch` returns `+0.0` without convolving while a ring holds only `+0.0`: every product with `+0.0` added to the `+0.0` start of the sum is `+0.0`. Instructions over 200 blocks from a cold start, against the amp stage skip: `idle` -17 %, `typical` -3.5 %, `organ-bass-fast` -3.5 %, `worst` -0.1 %.

## Implications

The deadline misses of the heavy presets (all seven chains fed) are not solved by skipping. The gain is for layers that have not sounded since the engine or the reverb type was built: idle hosts and programs that use few layers.

## Follow-ups

- The host rate converter of non-48 kHz chains (`canon_rate`) still convolves silent rings.
- The Spring routine (`FwReverb`) is not skipped.
