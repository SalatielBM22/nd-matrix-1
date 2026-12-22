# An effect in FX Core1 of the unified LLE engine: organ key, reverb off and on (`ns4-lle4`, D455)

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 (container at `0x79CB30`, fnv1a64 `5fd75f195e3671be`) unpacked to `target/fw_unpacked/`; the five DSP images; "Program/Bank A/B3 Old Forest.ns4p" from the v1.66 factory bank, put into an EEPROM image with `tools/arm_program_load.build_image`; the ARM boot message log of `tools/arm_bulk_tables.py capture`. Builds on [lle4-live-audio](lle4-live-audio.md), [lle-program-reverb](lle-program-reverb.md), [lle-boot-slot-counts](lle-boot-slot-counts.md), [lle-fx-stage-install](lle-fx-stage-install.md), [fx-contexts](fx-contexts.md).
- **Question:** what stops the unified engine (`LleEngine`, `lle_engine_run`) from running one instrument through an effect in the FX cores, and what does the smallest opt-in step give?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. What was missing before this change

| Piece | State on `main` before | Tag |
|---|---|---|
| Tone chip to FX Core1 audio | Present: `default_routes` sums PNO core 1 (organ lane) into the FX1 input and FX1 goes to the host ([lle4-live-audio](lle4-live-audio.md) s1). The wiring itself is not the hardware's | ASSUMED wiring, VERIFIED run |
| DMA | The engine moves audio with the offline `AudioBus` (D247). The SPORT DMA model (D364) is used by `sharc-org` only, not by the engine | VERIFIED (source) |
| External SDRAM window | Modelled (D247). Not a blocker for this run | VERIFIED |
| Enable gating, pool sizes | The pump constructor reads each stage pool size from the DSP. Unserved, every pool is empty and no stage is installed. The served reads (`NS4_LLE_BOOT_POOLS`, D312) were wired into the golden harness only | VERIFIED ([lle-boot-slot-counts](lle-boot-slot-counts.md)) |
| Enable gating, pump schedule | Nothing in `Arm0` runs the stage pumps after the boot. The host that does (`FxInstallAt`) was wired into the golden harness only | VERIFIED ([lle-fx-stage-install](lle-fx-stage-install.md) rounds 3, 4) |
| Enable gating, the effect | A program recall does not install its reverb. The firmware edit `kRvbType` sent to the FX units does (D313), again in the golden harness only (`NS4_LLE_FX_EDIT`) | VERIFIED ([lle-program-reverb](lle-program-reverb.md) s1) |

So `lle_engine_run` could not enable any effect. The golden harness could, with several environment variables.

## 2. The opt-in step

`lle_engine_run --fx-reverb off|0..=11` (code: `crates/nord-lle/src/fx_effect.rs`). Without the flag nothing changes.

| Flag value | Pool reads served | Pumps from tick 1,000 every 50 ticks (ASSUMED schedule) | `kRvbType` edit |
|---|---|---|---|
| absent | no | no | no |
| `off` (dry reference) | yes | yes | no |
| `0..=11` (wet) | yes | yes | yes, to the FX Core1 units only |

**Which units.** The 12 FX units are L0, L1, L2, L4, L5 on FX Core1, L6, L7, L8, L10, L11 on FX Core2, and L3, L9 (organ) on PNO core 1 ([fx-contexts](fx-contexts.md) s2). The edit goes to the first group only. Measured with a temporary unit filter (type 3, 14,000 ticks, 0.22 to 0.30 s window). **This table is not reproducible from the tree:** the unit filter was a temporary edit of `fx_unit_edit::apply` and is not committed:

| Units edited | `pno1` peak | Host 0.22 to 0.30 s RMS | Reading |
|---|---:|---:|---|
| none (dry) | 0.180207 | -55.9 dB | reference |
| L0 alone | 0.180207 | -47.1 dB | FX Core1 alone gives the tail |
| L0, 1, 2, 4, 5 | 0.180207 | -47.1 dB | same numbers as L0 alone |
| L6, 7, 8, 10, 11 | 0.180207 | -55.9 dB | same numbers as dry |
| L3, L9 | 0.221851 | -44.4 dB | changes the tone chip itself, not FX Core1 |

## 3. Results

B3 Old Forest, key 60 velocity 100 on at ARM tick 2,000, off at 5,000, master volume 127 injected.

**Default path unchanged** (VERIFIED on one machine; local only, CI has no firmware, commands in s5). The binary built before the change and after it, without the flag, over 6,000 ticks: digest `94ba77577015b455` both, identical WAV (SHA-256 `ce89ceed...36b1323`). `lle_golden --scenario pno-key --ticks 14000` pins written by the old binary match on the new one, default and with `NS4_LLE_BOOT_POOLS=1 NS4_LLE_FX_INSTALL=1000,50 NS4_LLE_FX_EDIT=1BA=3` (both audible: host peaks `3c797eff` and `3d331df1`). The census tools run `lle_golden`, so their input path is the one pinned here; the census itself was not re-run.

**Stage words sent to FX Core1** (VERIFIED, `--dump-msgs`):

| Routine | Dry | Wet (type 3) |
|---|---:|---:|
| `0x124AF2`, `0x124CD0` (amp rows) | 3, 2 | 3, 2 |
| `0x124CE8` (pre-stage) | 0 | 5 |
| `0x120FDB`, `0x1211C1` (multi-tap reverb) | 0, 0 | 3, 2 |

FX Core2 receives none of these in either run.

**Host level, dry against wet** (EMPIRICAL, `lle_engine_run --ticks 30000`, RMS of both channels, windows in seconds at 43,402.34 Hz):

| Run | 0.10 to 0.20 (note) | 0.22 to 0.40 | 0.40 to 0.60 | 0.60 to 0.80 | 0.80 to 1.00 | 1.00 to 1.25 | L/R correlation after 0.3 s |
|---|---:|---:|---:|---:|---:|---:|---:|
| `off` | -36.8 | -57.2 | -67.3 | -69.5 | -71.5 | -72.0 | +0.996 |
| 3 (Booth, pre-delay) | -36.8 | -46.6 | -58.9 | -71.3 | -84.1 | -91.8 | +0.314 |
| 8 (Hall) | -36.8 | -61.6 | -67.0 | -66.8 | -64.7 | -65.2 | -0.007 |
| 10 (Cathedral) | -36.8 | -62.7 | -62.2 | -66.4 | -65.6 | -63.7 | +0.237 |

The held note keeps its level (within 0.1 dB). Booth adds 10.6 dB and 8.4 dB after the key. Hall and Cathedral are first 4.4 and 5.5 dB **below** dry (the stage also replaces the dry level of the bus, cause not isolated), then 2.7 to 8.3 dB above it from 0.60 s. The type names and longer pre-delays of Hall and Cathedral are those of [lle-reverb-compare](lle-reverb-compare.md). The tone chip digest is equal in all four runs. Each of `off`, 3, 8 and 10 gave identical digests on two runs of 14,000 ticks.

**The dry reference is not the default render** (EMPIRICAL). Running the pumps also installs the amp rows of FX Core1 and the PNO core 1 chain: `pno1` peak goes from 0.099 to 0.180 and the host peak from 0.015 to 0.027. Compare wet with `off`, never with a run without the flag. `NS4_LLE_FIR_ACCEL=1` gave the same host WAV levels and the same `fx1` digest for `off` and 3.

No hardware comparison is made. One program, one note.

## 4. Still missing

| Item | What is known |
|---|---|
| Real wiring | The organ lane reaches FX1 through the ASSUMED `default_routes` and is processed by unit L0 (the synth A unit). On the hardware the organ has its own units L3 and L9 on PNO core 1. The strip link `pno2 -> fx1` and the alias `pno1 -> pno2` stay opt-in environment variables, not read by `LleEngine` |
| Other effects | Only the reverb type. Mod, delay, compressor and amp type edits were not tried here; rounds 8 and 9 of [lle-fx-stage-install](lle-fx-stage-install.md) predate the served pools |
| FX Core2 | No stage words arrive and its output is exact zero (output pointer in the DMA view `0x0A0B00C8`, [lle4-live-audio](lle4-live-audio.md)) |
| Piano | Needs the SMP voice (library bind) and the `pno2 -> fx1` strip link; `--library` still renders silence ([a52-library-bind](a52-library-bind.md)) |
| Synth, sample | Needs a voice start on SY (`--sample`), which this flag refused to combine with. Lifted 2026-12-22: the two run together ([native-vs-lle-full-sound](native-vs-lle-full-sound.md) uses both) |
| Pump schedule | Tick 1,000 every 50 ticks is the harness's choice; what schedules the pumps on hardware is open |

## 5. Reproduce

Local files only, as in [lle4-live-audio](lle4-live-audio.md) s5. `DIR/arm/eeprom.bin` holds B3 Old Forest and `DIR/arm/boot_log.jsonl` the boot log.

```bash
NS4_LLE_DIR=$PWD/.reference/img cargo test --release -p nord-lle --test fx_effect -- --nocapture
```

```bash
cargo run --release -p nord-tools --bin lle_engine_run -- --dir .reference/img --ticks 30000 --note-on 2000:60:100 --note-off 5000:60 --boot-log .reference/img/arm/boot_log.jsonl --volume 127 --fx-reverb off --wav target/fx-dry.wav
```

The test prints the dry and type 3 levels of the 14,000 tick windows (+10.6 dB at 0.22 to 0.40 s, +8.9 dB at 0.40 to 0.58 s) and skips without local data.

**Level table of s3** (types `off`, 3, 8, 10, 30,000 ticks):

```bash
for t in off 3 8 10; do cargo run --release -p nord-tools --bin lle_engine_run -- --dir .reference/img --runs 1 --ticks 30000 --note-on 2000:60:100 --note-off 5000:60 --boot-log .reference/img/arm/boot_log.jsonl --volume 127 --fx-reverb $t --wav target/fx-$t.wav; done
```

```bash
uv run python - <<'PY'
import sys
import numpy as np
sys.path.insert(0, "tools")
from wav_stats import read_wav
for t in ("off", "3", "8", "10"):
    x, sr = read_wav(open(f"target/fx-{t}.wav", "rb").read())
    w = [(0.1, 0.2), (0.22, 0.4), (0.4, 0.6), (0.6, 0.8), (0.8, 1.0), (1.0, 1.25)]
    db = [10 * np.log10(np.mean(x[int(a * sr) : int(b * sr)] ** 2)) for a, b in w]
    l, r = x[int(0.3 * sr) :].T
    print(t, " ".join(f"{v:.1f}" for v in db), f"corr {l @ r / np.sqrt((l @ l) * (r @ r)):+.3f}")
PY
```

**Two-run identity** (s3): the same renderer command with `--ticks 14000` and without `--runs 1` prints `determinism over 2 runs: IDENTICAL`, for `off`, 3, 8 and 10.

**Stage words** (s3): add `--ticks 14000 --runs 1 --dump-msgs target/msg-$t` for `off` and 3, then:

```bash
grep -ohE "=0x0*12(0fdb|11c1|4af2|4cd0|4ce8)$" target/msg-3/fx1.msgs | sort | uniq -c
```

**Default path** (s3): run the renderer with `--ticks 6000` and no `--fx-reverb`, once built at `667382ef` (before this change) and once after, and compare the `digest` line and the WAV. For the golden pins, `lle_golden` reads the boot log from the image directory root (`.reference/img/boot_log.jsonl`) and the EEPROM from `arm/eeprom-organ.bin`:

```bash
cargo run --release -p nord-tools --bin lle_golden -- --dir .reference/img --scenario pno-key --ticks 14000 --write --pins target/pin.txt
```

Run it at `667382ef`, then run the same command with `--check` instead of `--write` after the change. Repeat both with `NS4_LLE_BOOT_POOLS=1 NS4_LLE_FX_INSTALL=1000,50 NS4_LLE_FX_EDIT=1BA=3` and another pin file.

## Implications

- The unified engine can run a firmware-installed effect in FX Core1 on real tone chip audio, as an opt-in, with a dry reference that differs by the edit alone.
- The gating needed (pool sizes, pump schedule, unit edit) is host work standing in for firmware behaviour that `Arm0` does not reach by itself.

## Follow-ups

1. Find what schedules the pumps and sends the edit on a recall, so the flag can go away.
2. Route the organ lane to the units it belongs to, and the strip and alias links into `LleEngine`.
3. FX Core2: stage install and the DMA-view output pointer.
