# OQ20 measurements M2 and M3: LLE piano level across velocities and without the SMP bus tap

- **Checked:** 2026-12-20
- **Sources (local, never committed):** `C:/tmp/census/piano` (v1.66 golden world for `Astoria Grand`, `piano.npno`, `eeprom-piano.bin`, `boot_log.jsonl`), `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, `tools/piano_oq20_velocities.py` (new, unit-tested in `tools/tests/test_piano_oq20_velocities.py`), `lle_golden --scenario smp-key --ticks 6000 --velocity V` (with `SMP_BUS_TAP` and with `NS4_LLE_SMP_NO_BUS_TAP=1`), `ns4 render-patch` (`--frames 24000 --hold 6000`, default and `--piano-slew-fw`), `tools/compare_core_lle.py` held-RMS convention (mono mix, ~0.130–0.134 s held window, 48 kHz common rate). Prior note: `docs/research/piano-oq20-lle-gap.md` (PR #983), [piano-level-decomposition](piano-level-decomposition.md) (D331), [smp-bus-tap](smp-bus-tap.md) (D235). Numbers only; no firmware bytes, samples, or WAVs are committed.
- **Question:** (M2) Does the LLE piano level scale with MIDI velocity like the native models (`default` and `--piano-slew-fw`) across velocities 32, 64, 100, 127 on `Astoria Grand` note 60? (M3) Where does `SMP_BUS_TAP` (`DM(0x9404E)`) sit in the level when compared against the unmodified post-stage ring buffer (`NS4_LLE_SMP_NO_BUS_TAP=1`)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| M2: velocity slope (dB per MIDI velocity unit, 32..127) | **Identical to `--piano-slew-fw` and within 0.006 dB/vel of default:** LLE host `0.2403`, LLE SMP `0.2398`, native `--piano-slew-fw` `0.2405`, native default `0.2342` | VERIFIED (run) |
| M2: velocity-independence of the gap | `LLE host − --piano-slew-fw` is **+8.30 to +8.35 dB** (0.05 dB spread); `LLE SMP − --piano-slew-fw` is **+11.62 to +11.71 dB** (0.09 dB spread); `LLE host − default` is **-10.64 to -11.58 dB** (0.94 dB spread). The missing ~8.3 / ~11.7 dB in `--piano-slew-fw` and ~10.8 dB vs default are **pure velocity-independent constants**, not a stroke-velocity slope mismatch | VERIFIED (run) |
| M2: FX output stage attenuation | `LLE SMP − LLE host` is **+3.28 to +3.39 dB** across all four velocities | VERIFIED (run) |
| M3: without `SMP_BUS_TAP` (velocity 100) | The ring buffer is **not** digital zero (7,744 / 10,850 nonzero SMP frames from `first=1458`), but it sits at **-96.35 dBFS peak** (SMP) / **-104.88 dBFS peak** (host) — **80.3 dB** (SMP) / **86.1 dB** (host) **quieter** than with the tap (-16.06 / -18.76 dBFS peak). The tap does not add a spurious +10 dB gain; without it the post-stage gate is closed and the ring is effectively silent | VERIFIED (run) |
| Default change | None (D22). Measurement only. | VERIFIED |

## 2. M2: level table (`Astoria Grand`, note 60, `ticks=6000`, held RMS dBFS)

`diff` = LLE minus native. Held window length reported by `compare_core_lle.py` is 0.130–0.134 s.

| Vel | LLE SMP | LLE host | Native default | Native `--piano-slew-fw` | Host − default | Host − slew | SMP − default | SMP − slew | SMP − host |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 32 | -42.40 | -45.76 | -34.74 | -54.11 | -11.02 | +8.35 | -7.66 | +11.71 | +3.36 |
| 64 | -34.28 | -37.60 | -26.02 | -45.92 | -11.58 | +8.32 | -8.24 | +11.65 | +3.32 |
| 100 | -25.33 | -28.72 | -17.93 | -37.02 | -10.79 | +8.30 | -7.40 | +11.68 | +3.39 |
| 127 | -19.78 | -23.06 | -12.41 | -31.39 | -10.64 | +8.33 | -7.35 | +11.62 | +3.28 |

Peak levels (dBFS, whole file):

| Vel | LLE SMP peak | LLE host peak | Native default peak | Native `--piano-slew-fw` peak |
|---:|---:|---:|---:|---:|
| 32 | -19.47 | -22.17 | -28.21 | -29.17 |
| 64 | -17.82 | -20.51 | -18.67 | -28.46 |
| 100 | -16.06 | -18.76 | -8.94 | -27.12 |
| 127 | -10.58 | -13.92 | -2.69 | -22.15 |

OLS slope of held RMS vs MIDI velocity (`32, 64, 100, 127`):

- `LLE host`: **0.2403 dB/vel**
- `LLE SMP`: **0.2398 dB/vel**
- `native default`: **0.2342 dB/vel**
- `native --piano-slew-fw`: **0.2405 dB/vel**

(Note: the earlier 0.11–0.128 dB/vel figure quoted from [piano-transcription](piano-transcription.md) / D79 was measured across multi-note clips with transcribed velocities, not a single held C4 of `Astoria Grand`.)

## 3. M3: `SMP_BUS_TAP` vs post-stage ring buffer (velocity 100, `ticks=6000`)

| Configuration | SMP frames (nonzero) | SMP first | SMP peak (dBFS) | SMP all-file RMS (dBFS) | Host peak (dBFS) | Host all-file RMS (dBFS) |
|---|---:|---:|---:|---:|---:|---:|
| With `SMP_BUS_TAP` (`DM(0x9404E)` int × `2^-29`) | 10,850 | 1,458 | -16.06 | -28.25 | -18.76 | -31.30 |
| `NS4_LLE_SMP_NO_BUS_TAP=1` (ring buffer) | 10,850 (7,744) | 1,458 | -96.35 | -121.96 | -104.88 | -130.51 |
| **No-tap minus tap** | — | 0 | **-80.30 dB** | **-93.70 dB** | **-86.12 dB** | **-99.21 dB** |

Both runs receive the same ARM message counts (`smp posts=2101 after-pass-2=2077 last-pass=3437`, `fx1 posts=3509`, `fx2 posts=2765`).

## 4. Reproduce

```bash
CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 build --release -p nord-tools --bin lle_golden -p nord-core --bin ns4
uv run python tools/piano_oq20_velocities.py \
    --world C:/tmp/census/piano \
    --backup "C:/dev/nord-stage-4-emulator/.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" \
    --bin target/ci1100/release \
    --work C:/tmp/oq20-vel \
    --out C:/tmp/oq20-vel/summary.json
```

New opt-in harness flags used (defaults unchanged, pins unchanged):

- `lle_golden --velocity V` (1..=127, default 100; `crates/nord-lle/src/golden/{scenario,cli}.rs`)
- `NS4_LLE_SMP_NO_BUS_TAP=1` (`crates/nord-lle/src/golden/fw.rs`)

## Implications

- M2 rules out velocity scaling as the cause of either the ~10.8 dB gap (`LLE host − native default`) or the ~11.7 dB gap (`LLE SMP − native --piano-slew-fw`): the LLE and native models share the same ~0.24 dB/vel slope on `Astoria Grand` C4, and the offset vs `--piano-slew-fw` is flat to within ±0.045 dB across 32..127.
- M3 shows the `SMP_BUS_TAP` stand-in is not inflating the SMP level by ~10 dB; without it, the closed post-stage gate leaves the ring ~80 dB down (-96.35 dBFS peak).
- Only M1 (direct digital USB audio capture from Nord Stage 4 hardware at known velocity and master knob stop) remains to settle the absolute level offset between the hardware, the native default, and the LLE chain. Do not change any default or add a compensating constant until M1 exists (D22, D331).

## Follow-ups

1. **M1 (hardware capture):** 24-bit USB audio capture of `Astoria Grand` C4 at MIDI velocities 32, 64, 100, 127, master volume at stop, Touch Medium.
2. **Closed post-stage gate (ns4-d83b / OQ41):** identify what re-opens the SMP gate words `0x9403E`, `0x94042`, `0x94046`, `0x9404A` after the ARM settle job writes 0.0.
3. **Constant +11.7 dB offset in `--piano-slew-fw`:** audit why the opt-in slew path sits 11.6–11.7 dB under the LLE SMP lane uniformly across all velocities (the stroke level / hold gain `0.21875` vs the raw `DM(0x9404E)` bus word scale).
