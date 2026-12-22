#!/usr/bin/env python3
"""Same-program census of the FX1 stage: LLE FX Core1 out against the native render.

`docs/research/fx1-stage-gains.md`. For each factory program of one engine (single layer, no split,
no arpeggiator) this stores the program in an ARM EEPROM, captures the boot log with it, runs
`lle_engine_run` for one held note (60, velocity 100, `--synth-tap`, `--volume 127`) and renders
the same note with `ns4 render-patch`. It writes one CSV row of derived numbers per program.

    python tools/lle_fx1_census.py run --work target/lle_fx1 --images target/lle_img \
        --eeprom target/oled/eeprom.bin --unpacked target/fw_unpacked --backup BK.ns4b \
        --bin target/release --synth 24 --organ 8 --jobs 4 --csv fx1-census.csv

`--images` holds `FX PNO ORG SY SMP` (`docs/research/golden-audio.md`), `--eeprom` the base image of
`arm_store.py store`. Images, programs, logs and WAVs stay in `--work` (git-ignored, D20, D128).
Provenance: EMPIRICAL (measurement script).
"""

from __future__ import annotations

import argparse
import csv
import json
import math
import re
import shutil
import statistics
import struct
import subprocess
import sys
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import fx1_bus_gains as bg

MASTER_GAIN = bg.MASTER_GAIN
# FX core 1 words probed: the first 2D block pair, the synth A bus, the master output, the left and
# right targets of record 7 (the synth A record that can carry the layer fader).
LANE_WORD, BUS_WORD, OUT_WORD, ROW7_WORD = 0xC01BC, 0xC0458, 0xC04D8, 0xC27EA
# EMPIRICAL (this script's run choice): note on at tick 7,000, off at 12,000 of 14,000 (24,000
# ticks per second, `golden-audio.md` s1), so the key is held 0.208 s. The LLE peak runs to the last
# tick, so the native render holds the same time and is read to the same end, at 48 kHz.
TICKS, ON, OFF = 14000, 7000, 12000
HOLD_FRAMES = (OFF - ON) * 2
WINDOW_FRAMES = (TICKS - ON) * 2  # note on to the last LLE tick
CHIPS = ("FX", "PNO", "ORG", "SY", "SMP")
FIELDS = ("program", "engine", "level", "lane", "bus", "out", "row7", "input_gain", "downstream",
          "fader", "dac", "native", "gap_db")  # fmt: skip
_PROBE = re.compile(
    r"^probe fx1:(0x[0-9a-f]+)\+\d+: peak ([\d.]+),(?:.*last \[([0-9a-f ]+)\])?", re.M
)


def parse_probes(log: str) -> dict[int, tuple[float, list[float]]]:
    """`{address: (peak, last words as floats)}` of the FX1 probe lines of a run log."""
    out = {}
    for m in _PROBE.finditer(log):
        words = [struct.unpack(">f", bytes.fromhex(w))[0] for w in (m[3] or "").split()]
        out[int(m[1], 16)] = (float(m[2]), words)
    return out


def gains(probes: dict[int, tuple[float, list[float]]]) -> dict[str, float | None]:
    """Bus over lane (the per-bus rows) and master output over `bus * master word` (the rest)."""
    lane, bus, out = (probes[a][0] for a in (LANE_WORD, BUS_WORD, OUT_WORD))
    row7 = probes[ROW7_WORD][1]
    return {
        "lane": lane,
        "bus": bus,
        "out": out,
        "row7": row7[0] if row7 else None,
        "input_gain": bus / lane if lane else None,
        "downstream": out / (bus * MASTER_GAIN) if bus else None,
    }


def fader_law(level: float) -> float:
    """`(v / 127)^2` of a 0..1 program level (`synth-layer-level-law.md` s2)."""
    return (round(level * 127.0) / 127.0) ** 2


def render_args(ns4: Path, prog: Path, wav: Path) -> list:
    """The native render of `prog` over the window of the LLE run."""
    args = [ns4, "render-patch", prog, "--note", 60, "--velocity", 100]
    return [*args, "--frames", WINDOW_FRAMES, "--hold", HOLD_FRAMES, "--wav", wav]


def engine_of(program: dict) -> str | None:
    """`synth` or `organ` for a program with that one section, no split, one layer and no arp."""
    g = program.get("global", {})
    if g.get("split_enabled"):
        return None
    section = g.get("section_enable_i")
    if section == 4:  # EMPIRICAL: bit 2 of the scene I section mask is the organ.
        return "organ"
    if section != 1:  # EMPIRICAL: bit 0 is the synth.
        return None
    synth = program.get("synth", {})
    on = [k for k in ("layer_a", "layer_b", "layer_c") if synth.get(k, {}).get("enabled")]
    if on != ["layer_a"] or synth["layer_a"].get("arp_enabled"):
        return None
    return "synth"


def gap_db(dac: float, native: float) -> float | None:
    return 20.0 * math.log10(dac / native) if dac > 0 and native > 0 else None


def summary(values: list[float]) -> str:
    if not values:
        return "n=0"
    sd = statistics.stdev(values) if len(values) > 1 else 0.0
    return f"n={len(values)} median={statistics.median(values):+.2f} sd={sd:.2f}"


def sh(cmd: list, log: Path | None = None) -> str:  # pragma: no cover - runs tools
    res = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, check=True)
    if log:
        log.write_text(res.stdout)
    return res.stdout


def wav_peak(path: Path, frames: int) -> float:  # pragma: no cover - reads a render
    from wav_stats import read_wav

    data, _rate = read_wav(path.read_bytes())
    return float(abs(data[:frames]).max())


def one(job: tuple, a: argparse.Namespace) -> dict:  # pragma: no cover - needs firmware
    name, engine, level, blob = job
    d = a.work / name
    (d / "arm").mkdir(parents=True, exist_ok=True)
    for c in CHIPS:
        if not (d / c).exists():
            (d / c).symlink_to((a.images / c).resolve())
    for f in ("bank0_CODE.bin", "bank0_SRAM.bin"):
        shutil.copy(a.unpacked / f, d / "arm" / f)
    prog = d / f"{name}.ns4p"
    prog.write_bytes(blob)
    here = Path(__file__).resolve().parent
    py = sys.executable
    sh([py, here / "make_program_eeprom.py", a.eeprom, prog, d / "arm" / "eeprom.bin"])
    code, sram = a.unpacked / "bank0_CODE.bin", a.unpacked / "bank0_SRAM.bin"
    capture = [py, here / "arm_bulk_tables.py", "capture", code, sram]
    sh([*capture, "--eeprom", d / "arm" / "eeprom.bin", "--out", d / "bulk"])
    probes = []
    for word in (LANE_WORD, BUS_WORD, OUT_WORD, ROW7_WORD):
        probes += ["--probe", f"fx1:{word:#X}:2"]
    run = [a.bin / "lle_engine_run", "--dir", d, "--ticks", TICKS, "--runs", 1, "--synth-tap"]
    run += ["--boot-log", d / "bulk" / "boot_log.jsonl", "--volume", 127]
    run += ["--note-on", f"{ON}:60:100", "--note-off", f"{OFF}:60", *probes]
    log = sh(run, d / "run.log")
    wav = d / "native.wav"
    sh(render_args(a.bin / "ns4", prog, wav))
    g = gains(parse_probes(log))
    # organ lanes reach the DAC through a bus this harness does not know: no DAC figure for them
    dac = 2.0 * g["out"] if engine == "synth" else 0.0
    native = wav_peak(wav, WINDOW_FRAMES)
    return {
        "program": name,
        "engine": engine,
        "level": level,
        **g,
        "fader": fader_law(level) if engine == "synth" else None,
        "dac": dac,
        "native": native,
        "gap_db": gap_db(dac, native),
    }


def programs(backup: Path, ns4: Path, work: Path, want: dict) -> list:  # pragma: no cover
    """`(name, engine, level, bytes)` of the first `want[engine]` programs of each engine."""
    got, left = [], dict(want)
    with zipfile.ZipFile(backup) as z:
        for entry in sorted(n for n in z.namelist() if n.endswith(".ns4p")):
            name = re.sub(r"[^A-Za-z0-9]+", "_", entry.split("/", 1)[1][:-5])
            blob = z.read(entry)
            tmp = work / "pick.ns4p"
            tmp.write_bytes(blob)
            program = json.loads(sh([ns4, "inspect", tmp, "--json"]))
            engine = engine_of(program)
            if engine and left.get(engine, 0) > 0:
                left[engine] -= 1
                level = program["synth"]["layer_a"]["level"] if engine == "synth" else 1.0
                got.append((name, engine, level, blob))
    return got


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - thin CLI
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("cmd", choices=["run"])
    for name in ("work", "images", "eeprom", "unpacked", "backup", "bin", "csv"):
        ap.add_argument(f"--{name}", type=Path, required=True)
    ap.add_argument("--synth", type=int, default=24)
    ap.add_argument("--organ", type=int, default=8)
    ap.add_argument("--jobs", type=int, default=4)
    a = ap.parse_args(argv)
    a.work.mkdir(parents=True, exist_ok=True)
    jobs = programs(a.backup, a.bin / "ns4", a.work, {"synth": a.synth, "organ": a.organ})

    def safe(job):
        try:
            return one(job, a)
        except (subprocess.CalledProcessError, KeyError) as e:
            print(f"{job[0]}: failed: {e}", file=sys.stderr)
            return None

    with ThreadPoolExecutor(a.jobs) as pool:
        rows = [r for r in pool.map(safe, jobs) if r]
    with a.csv.open("w", newline="") as f:
        w = csv.DictWriter(f, FIELDS, lineterminator="\n")
        w.writeheader()
        for r in rows:
            w.writerow({k: f"{v:.6g}" if isinstance(v, float) else v for k, v in r.items()})
    print("synth gap dB:", summary([r["gap_db"] for r in rows if r["gap_db"] is not None]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
