# LLE real-time gates measurement (`ns4-lle3`, `ns4-lle9`)

- **Checked:** 2026-12-20
- **Commit:** `4366ff9f77f3f10dfc096ae831eadf9fd7d860fa` (`origin/main`, branch `agy/lle-gates-measure`)
- **Host:** `AMD Ryzen 9 5900XT 16-Core Processor`, 16 cores / 32 logical processors, `MaxClockSpeed = 3301 MHz` (`Get-CimInstance Win32_Processor`), Windows
- **Host load caveat:** all runs below were taken on a **heavily loaded host** (other builds/sessions running: `before`/`after` 48–100%, `peak` 94–100%, above the 10% limit of `lle_gates`). Therefore every wall-clock row is marked **INDICATIVE (host loaded)**; no gate receives a clean wall-clock PASS/FAIL verdict. Structural counter gates (`tools/uop_gates.py`) are deterministic and unaffected by host load.
- **Sources:** `crates/nord-tools/src/bin/lle_gates.rs` and `lle_gates/` (binary target is `lle_gates`, underscore, not `lle-gates`); read-only reference images `C:\dev\nord-stage-4-emulator\target\fw168\sram66` (SHARC `ORG`/`PNO` Core2), `C:\dev\nord-stage-4-emulator\target\fw_unpacked` (`bank0_CODE.bin`, `bank0_SRAM.bin`), `C:\dev\nord-stage-4-emulator\target\oled\eeprom.bin`; load script `docs/research/data/org-system-load-core2.script`. Prior baselines: [sharc-lle-realtime](sharc-lle-realtime.md), [sharc-compiler-design](sharc-compiler-design.md), [arm0-jit-design](arm0-jit-design.md), [arm0-rust-runtime](arm0-rust-runtime.md), [lle-gates-howto](lle-gates-howto.md), [lle-engine-run](lle-engine-run.md).
- **Question:** With exactness verified first and 3 repeated measured rounds per engine/tier (min and median reported), can the current LLE SHARC (`ORG`/`PNO` Core2) and ARM0 engines meet real-time budgets on this machine, which gates fail and by how much, and what optimisations close the gap?

## 1. Real-time budgets (48 kHz vs native DSP frame rate)

| Domain | Frame / tick rate | Pass / tick budget | Source & provenance |
|---|---|---|---|
| SHARC pass (2 frames at native rate) | 43,402.34375 Hz (`F`) | **46.08 us/pass** | `VERIFIED`: `crates/nord-sharc/src/audio_clock.rs` (D266), `audio-clock.md` |
| SHARC pass (equivalent at 48 kHz) | 48,000 Hz (2 frames) | **41.67 us/pass** | Derived: 2 / 48,000 s (9.6% tighter than 46.08 us) |
| SHARC G3-RT (Tier 1 limit) | 43,402.34375 Hz | **<= 59.9 us/pass** (1.3 x 46.08 us) | `ASSUMED`: `sharc-compiler-design.md` s12 |
| SHARC G3 ORG pass | 43,402.34375 Hz | **<= 115.0 us/pass** (161 / 1.4) | `ASSUMED`: `sharc-compiler-design.md` s12 |
| ARM0 tick (1 ms framing) | 1,000 Hz | **< 1,000 us/tick** | `ASSUMED`: `arm0-jit-design.md` s13, `lle_gates` |
| ARM0 steady tick (24 kHz framing) | 24,000 Hz | **<= 10.4 us/tick** (0.25 core) | `ASSUMED`: `arm0-jit-design.md` G4 |

For a real-time 48 kHz host buffer of N frames, throughput is unchanged: 128/256/512-frame buffers absorb jitter, they do not reduce the CPU time per pass. All 7–8 SHARC cores plus ARM0 must fit inside the available cores with headroom.

## 2. Commands run

Build:

```powershell
$env:CARGO_TARGET_DIR = "target/ci1100"
cargo +1.100.0 build --release -p nord-tools --bin lle_gates
```

Exactness-first measurement runs (3 measured rounds after 1 discarded warm-up round; `lle_gates` prints `median [min..max]`):

1. Synthetic smoke check:
   ```powershell
   target/ci1100/release/lle_gates.exe --synthetic --runs 3 --passes 300 --warmup 16 --indicative
   ```
2. SHARC ORG + PNO Core2 (with `org-system-load-core2.script`, `--uop-ranges probe`):
   ```powershell
   target/ci1100/release/lle_gates.exe --only sharc --sram-dir C:\dev\nord-stage-4-emulator\target\fw168\sram66 --org-msgs docs/research/data/org-system-load-core2.script --uop-ranges probe --runs 3 --passes 300 --warmup 16 --indicative --json target/ci1100/lle_gates_sharc.json --uop-reports target/ci1100/uop_reports_sharc.json
   ```
3. SHARC ORG + PNO Core2 (short loaded ORG probe, 1 warm-up + 5 passes):
   ```powershell
   target/ci1100/release/lle_gates.exe --only sharc --sram-dir C:\dev\nord-stage-4-emulator\target\fw168\sram66 --org-msgs docs/research/data/org-system-load-core2.script --uop-ranges probe --runs 1 --passes 5 --warmup 1 --engines interp,uop --indicative
   ```
4. SHARC ORG + PNO Core2 (idle-state pass, both steady for 300 passes):
   ```powershell
   target/ci1100/release/lle_gates.exe --only sharc --sram-dir C:\dev\nord-stage-4-emulator\target\fw168\sram66 --uop-ranges probe --runs 3 --passes 300 --warmup 16 --engines interp,uop,uop-checked --indicative --json target/ci1100/lle_gates_sharc_idle.json --uop-reports target/ci1100/uop_reports_sharc_idle.json
   ```
5. ARM0 tick loop (`--phase-scale 10`, all 3 budgets `200000,300000,456000`):
   ```powershell
   target/ci1100/release/lle_gates.exe --only arm --fw C:\dev\nord-stage-4-emulator\target\fw_unpacked --eeprom C:\dev\nord-stage-4-emulator\target\oled\eeprom.bin --budgets 200000,300000,456000 --runs 3 --phase-scale 10 --indicative --json target/ci1100/lle_gates_arm.json
   ```

(A full `--phase-scale 100` ARM0 run across all 3 budgets was started first and cancelled after 329 CPU-s / 8 min wall time under 100% host load; projected 25–40 min.)

## 3. Measured results

### 3.1 SHARC ORG Core2 and PNO Core2 (46.08 us/pass budget; 41.67 us at 48 kHz)

| Core / workload | Engine | Exactness | Steps/pass | Min us | Median us | Max us | p99 us (med) | RTF vs 46.08 us (med / min) | RTF vs 41.67 us (med) | Load peak % | Status |
|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Synthetic poll core | `interp` | PASS | 11 | 0.2 | 0.2 | 0.2 | 0.3 | 0.004x / 0.004x | 0.005x | 100 | wiring check |
| Synthetic poll core | `uop` | PASS | 11 | 0.3 | 0.3 | 0.3 | 1.0 | 0.007x / 0.007x | 0.007x | 100 | wiring check |
| ORG Core2 (load script, 16w+300p) | `interp` / `uop` / `uop-checked` | **FAIL** (`steady=NO`, 0 steps) | 0 | withheld | withheld | withheld | withheld | - | - | 100 | `EXACTNESS FAILED` (exit 3) |
| ORG Core2 (load script, 1w+5p, 1 run) | `interp` | PASS | 4,445 | 991.4 | 991.4 | 991.4 | 1,077.1 | 21.5x / 21.5x | 23.8x | 99 | INDICATIVE (1 run) |
| ORG Core2 (load script, 1w+5p, 1 run) | `uop` | PASS | 4,445 | 237.0 | 237.0 | 237.0 | 252.6 | 5.14x / 5.14x | 5.69x | 89 | INDICATIVE (1 run) |
| ORG Core2 (idle, 16w+300p) | `interp` | PASS | 4,265 | 329.5 | 496.5 | 519.3 | 1,230.3 | 10.8x / 7.15x | 11.9x | 99 | INDICATIVE |
| ORG Core2 (idle, 16w+300p) | `uop` | PASS | 4,265 | 105.6 | 178.5 | 197.1 | 521.4 | 3.87x / 2.29x | 4.28x | 100 | INDICATIVE |
| PNO Core2 (idle, run 2, 16w+300p) | `interp` | PASS | 4,266 | 385.4 | 581.3 | 590.4 | 1,675.1 | 12.6x / 8.36x | 14.0x | 94 | INDICATIVE |
| PNO Core2 (idle, run 2, 16w+300p) | `uop` | PASS | 4,266 | 106.1 | 106.5 | 174.6 | 246.5 | **2.31x / 2.30x** | **2.56x** | 100 | INDICATIVE |
| PNO Core2 (idle, run 4, 16w+300p) | `interp` | PASS | 4,266 | 520.3 | 564.1 | 579.8 | 791.2 | 12.2x / 11.3x | 13.5x | 58 | INDICATIVE |
| PNO Core2 (idle, run 4, 16w+300p) | `uop` | PASS | 4,266 | 173.4 | 194.6 | 203.6 | 270.0 | 4.22x / 3.76x | 4.67x | 94 | INDICATIVE |
| ORG / PNO Core2 | `aot` | n/a | - | - | - | - | - | - | - | - | needs `NORD_SHARC_AOT_HOT` tag |
| ORG / PNO Core2 | `uop-native` | n/a | - | - | - | - | - | - | - | - | not built (`nord-sharc/uop-native`) / not armed in `arm_for` |

Notes on SHARC rows:
- `uop-checked` matched the interpreter on all 300 measured idle passes for both ORG Core2 and PNO Core2 (`replay_checked = 300`).
- `uop` speedups over `interp` on the same run: **x5.46** (PNO Core2 run 2), **x2.90** (PNO Core2 run 4), **x2.78** (ORG Core2 idle), **x4.18** (ORG Core2 load, 1 run).
- `org-system-load-core2.script` alone causes ORG Core2 to leave steady state within 16 warm-up passes (`steps/pass = 0`, `steady = NO` on both `interp` and `uop`). `lle_gates` correctly refused to print timings and returned exit code 3 (`EXACTNESS FAILED`). Prior `sharc-lle-realtime.md` appended `--msg 0:0x3e021=1`.

### 3.2 SHARC structural gates (`tools/uop_gates.py`, host-load independent)

| Gate | Limit | ORG Core2 (idle, 4,265 steps) | PNO Core2 (idle, 4,266 steps) | Verdict |
|---|---|---|---|---|
| G2 `uops_per_step` | <= 1.35 | 1.00 | 1.00 | **PASS** |
| G2 `fast_step_share` | >= 0.90 | 0.934584 | 0.934365 | **PASS** |
| G2 `interp_step_share` | <= 0.06 | **0.0654162** | **0.0656353** | **FAIL** (+0.54 / +0.56 pp) |
| G2 `slow_exits_per_pass` | <= 20 | 0 | 0 | **PASS** |
| G2 `maintain_calls` | == 0 | 0 | 0 | **PASS** |
| G2 `smc` | == 0 | 0 | 0 | **PASS** |
| K3 `modeled_cycles_per_pass` | <= 290,000 | 228,380 | 228,486 | **PASS** |

(Note: with `org-system-load-core2.script` for 1w+5p, ORG Core2 had `interp_step_share = 6.82%`, `maintain_calls = 0`, `smc = 0`.)

### 3.3 ARM0 six-phase tick loop (`--phase-scale 10`, 1,000 us tick budget)

All 4 measured tiers (`plain`, `predecode`, `noskip`, `sb`) passed exactness (state hash and message digest equal) on all 3 budgets. `sb-native` is unavailable (`NativeBackend::compile` returns `None`).

| Budget (insns/tick) | Tier | Min med us | Median us | Max med us | Mean us (med) | p99 us (med) | Max tick us (worst run) | % ticks < 1 ms | RTF vs 1 ms (med) |
|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|
| 200,000 | `plain` | 135.3 | 139.2 | 145.4 | 1,229.6 | 9,758.4 | 64,091.8 | 78.6% | 0.14x |
| 200,000 | `predecode` | 120.0 | 131.0 | 135.0 | 518.9 | 4,637.5 | 10,933.9 | 80.7% | 0.13x |
| 200,000 | `noskip` | 1,831.2 | 1,880.0 | 2,038.7 | 3,571.2 | 36,323.6 | 93,290.8 | 0.0% | **1.88x** |
| 200,000 | `sb` (cold) | 6,191.8 | 8,947.0 | 21,786.3 | 11,079.7 | 39,864.7 | 246,617.3 | 0.0% | **8.95x** |
| 300,000 | `plain` | 132.0 | 132.9 | 133.3 | 1,083.9 | 8,791.6 | 11,463.6 | 86.1% | 0.13x |
| 300,000 | `predecode` | 126.4 | 133.3 | 134.2 | 550.2 | 3,858.3 | 93,536.4 | 85.1% | 0.13x |
| 300,000 | `noskip` | 2,594.8 | 2,635.2 | 2,889.8 | 3,213.7 | 9,074.3 | 18,310.8 | 0.0% | **2.64x** |
| 300,000 | `sb` (cold) | 15,265.8 | 15,655.3 | 18,410.0 | 21,597.6 | 83,646.1 | 191,147.1 | 0.0% | **15.66x** |
| 456,000 | `plain` | 136.2 | 138.1 | 147.3 | 1,464.0 | 18,825.9 | 32,687.6 | 88.1% | 0.14x |
| 456,000 | `predecode` | 117.2 | 122.3 | 124.6 | 511.7 | 4,916.0 | 7,478.5 | 89.5% | 0.12x |
| 456,000 | `noskip` | 4,180.8 | 4,217.8 | 4,616.8 | 4,997.7 | 13,319.0 | 24,591.0 | 0.0% | **4.22x** |
| 456,000 | `sb` (cold) | 32,084.2 | 37,321.3 | 38,942.9 | 40,006.4 | 183,992.7 | 292,121.8 | 0.0% | **37.32x** |

`noskip` implied throughput on this loaded host: ~106–114 M insns/s (vs 185–198 M insns/s reported in `arm0-rust-runtime.md` on a shared host at 49–99% load).

### 3.4 Tool defects found during real-firmware execution

1. **Binary name mismatch:** `docs/research/lle-gates-howto.md` and `lle_gates.rs` say `--bin lle-gates`, but `crates/nord-tools/Cargo.toml` has no `[[bin]]` alias, so the target is `lle_gates` (underscore).
2. **Empty `steady_us` reports `xinf`:** on the cold `--phase-scale 10` ARM0 run, every tick built a trace, leaving 0 build-free ticks. `lle_gates` reported `sb: p99 0 [0..0] us over the ticks without a trace build` and `ARM G2 sb over noskip = xinf` instead of `n/a: no build-free ticks`.

## 4. Which gates fail and by how much

| Gate | Target | Measured (best / median) | Gap / shortfall |
|---|---|---|---|
| **G2 `interp_step_share`** (structural, valid) | <= 6.00% | ORG 6.54%, PNO 6.56% (idle) | **FAIL by +0.54 to +0.56 pp** |
| **G3-RT SHARC Tier 1 (`uop`)** | <= 59.9 us (1.3 x 46.08) | PNO 106.1 / 106.5 us; ORG 105.6 / 178.5 us (idle, loaded host) | **~1.8x to 3.0x over G3-RT** (~2.3x to 3.9x over 46.08 us; ~2.5x to 4.3x over 41.67 us at 48 kHz) |
| **G3 ORG pass** | <= 115.0 us | ORG idle 105.6 min / 178.5 med; ORG load (1 run) 237.0 us | **min under 115 us idle, median 1.55x over; loaded 2.06x over** (host loaded) |
| **Gate 1b SHARC multi-core RT** | all cores < 46.08 us | PNO2 `uop` 2.31x, ORG2 `uop` 3.87x idle / 5.14x load (loaded host); prior AOT exact: ORG2 3.5x, PNO2 2.93x | **NO-GO** for exact real-time SHARC at 43.4 / 48 kHz |
| **ARM heavy tick under 1 ms** (`sb`, cold) | max < 1,000 us | p99 39,865–183,993 us; max 191,147–292,122 us (worst run); 0.0% < 1 ms | **FAIL by 191.1x–292.1x on the measured loaded host** (`sb` cold trace builds; quiet-host run still needed; prior `arm0-rust-runtime.md` runs were also on a shared host at 49–99% load) |
| **ARM0 `predecode` max tick** *(informational, not gated by `lle_gates`)* | < 1,000 us (reference) | p99 3,858–4,916 us; max 7,479–93,536 us; 80.7–89.5% < 1 ms | **7.5x–93.5x over 1 ms on the measured loaded host** (quiet-host run still needed) |
| **ARM0 G2 (`sb` vs `noskip`)** | >= x1.35 p99, ranges apart | not measurable at `--phase-scale 10` (0 build-free ticks; cold `sb` is 4.8x–8.8x *slower* due to trace builds) | **Unmeasured / tool bug (`xinf`)** |
| **ARM0 G3 (`sb-native`)** | >= x2.5 T1, < 1 ms @ 300k | `n/a` (`NativeBackend::compile` returns `None`) | **Unimplemented** |

**Bottom line:** On the measured loaded host, even the best idle-state SHARC Tier 1 (`uop`) run puts PNO Core2 at **2.3x slower than the 46.08 us pass budget** (2.56x slower than 41.67 us at 48 kHz), ORG Core2 at **3.9x–5.1x slower**, the gated ARM0 `sb` heavy tick at **191.1x–292.1x over 1 ms** (cold trace builds; informational `predecode` max is **7.5x–93.5x** over 1 ms) — before counting the other 5–6 cores. A quiet-host run is still needed for unflagged wall-clock verdicts on both SHARC and ARM0; because the single-core SHARC gap is 2.3x–5.1x even in idle passes (and all 7–8 cores must run concurrently), algorithmic/backend speedups remain necessary unless a quiet-host run refutes the loaded-host order of magnitude.

## 5. Ranked list of optimisations to close the gap

1. **Arm SHARC Tier 2 (`uop-native`, Cranelift) with register promotion & inline float family** — addresses the largest single bottleneck (per-uop dispatch + 40-bit float kernels in Tier 1, modeled ~x1.14–x1.65 vs Tier 1's 2.3–5.1x). Currently `arm_for` does not arm it and `NativeBackend` is incomplete.
2. **Close the final 0.54–0.56 pp of G2 `interp_step_share` in Tier 1** — eliminates the ~280 `core.step()` fallbacks per idle pass (low effort, deterministic win; brings G2 to PASS).
3. **Wire `Machine.sb` seam with idle skipping + finish ARM0 `NativeBackend` (`sb-native`)** — removes the cold trace-build penalty from steady ticks and lets ARM0 run at ~2.5–3.3x T1 on the non-idle load burst (still paired with the decoupled producer thread if worst tick > 1 ms).
4. **Fix `lle_gates` empty `steady_us` (`xinf` -> `n/a`) and add a quiet-host re-run** — gives valid, unflagged G2/G3/G3-RT verdicts on `AMD Ryzen 9 5900XT` once other builds are stopped, pinned to one CCD (`start /affinity 0x1 /high`).
5. **Fast-`f32` audio mode (opt-in, D256)** — once an audible null/listening test exists, native `f32` replaces the expensive 40-bit exact float kernels (~25% whole-pass win measured on v1 AOT; larger once dispatch is compiled out).
6. **Multi-core engine integration (`ThreadedBus` + `org1`/`fx`/`sy`/`smp` presets)** — parallelises cores across the 16 physical cores of this host (only helps after the slowest single core drops under 46.08 us).

## Implications

- **Gate 1b remains NO-GO** for exact real-time SHARC LLE on this machine, both at the native 43.4 kHz pass budget (46.08 us) and at 48 kHz (41.67 us).
- **Tier 1 `uop` is a real win over `interp`** (x2.8–x5.5 faster, bit-exact on 300/300 idle passes, `smc = 0`, `maintain_calls = 0`, `K3` PASS), and is the right baseline for Tier 2.
- **`lle_gates` works end to end on real firmware** and its exactness-first guard successfully caught a non-steady ORG Core2 load-script configuration before printing any timing.

## Follow-ups

1. Re-run `lle_gates` on a quiet host (< 10% background load), pinned to one CCD, with `--org-msgs` including `0 0x3e021 1` and `--phase-scale 100` for ARM0.
2. Fix `lle_gates`'s empty `steady_us` (`xinf` -> `n/a`) and either add `[[bin]] name = "lle-gates"` or update `lle-gates-howto.md` to `lle_gates`.
3. Add a separate PR to lower the remaining 0.56% `interp_step_share` in SHARC Tier 1 so G2 passes cleanly.
4. Build and benchmark `uop-native` once `arm_for` arms Tier 2.
